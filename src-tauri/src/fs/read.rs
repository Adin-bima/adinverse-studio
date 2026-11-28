use super::safe::{FsError, resolve};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use std::io::Read;
use std::path::Path;

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileContent {
    #[serde(rename_all = "camelCase")]
    Text { text: String, truncated: bool, size: u64 },
    #[serde(rename_all = "camelCase")]
    Image { mime: String, data_url: String, size: u64 },
    #[serde(rename_all = "camelCase")]
    Binary {
        size: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}

/// Images above this many pixels are not sent to the webview: decoding one costs about
/// 4 bytes per pixel, so 50 MP is already ~200 MB.
pub const MAX_IMAGE_PIXELS: u64 = 50_000_000;

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32)
}
fn le16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32)
}
fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn le24(b: &[u8], i: usize) -> Option<u32> {
    let x = b.get(i..i + 3)?;
    Some(x[0] as u32 | (x[1] as u32) << 8 | (x[2] as u32) << 16)
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    loop {
        // Markers may be padded with any number of 0xFF fill bytes.
        if *b.get(i)? != 0xFF {
            return None;
        }
        while *b.get(i + 1)? == 0xFF {
            i += 1;
        }
        let m = *b.get(i + 1)?;
        if matches!(m, 0xD0..=0xD9 | 0x01) {
            i += 2;
            continue;
        }
        if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return Some((be16(b, i + 7)?, be16(b, i + 5)?));
        }
        i += 2 + be16(b, i + 2)? as usize;
    }
}

/// Width and height read from the file header (PNG, JPEG, GIF, WebP, BMP); None when unknown.
pub fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16) == Some(b"IHDR") {
        return Some((be32(b, 16)?, be32(b, 20)?));
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some((le16(b, 6)?, le16(b, 8)?));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        return jpeg_size(b);
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16)? {
            b"VP8 " => Some((le16(b, 26)? & 0x3FFF, le16(b, 28)? & 0x3FFF)),
            b"VP8L" => {
                let x = b.get(21..25)?;
                let w = 1 + (x[0] as u32 | ((x[1] as u32 & 0x3F) << 8));
                let h = 1 + ((x[1] as u32 >> 6) | (x[2] as u32) << 2 | ((x[3] as u32 & 0x0F) << 10));
                Some((w, h))
            }
            b"VP8X" => Some((le24(b, 24)? + 1, le24(b, 27)? + 1)),
            _ => None,
        };
    }
    if b.starts_with(b"BM") {
        let dib = u32::from_le_bytes(b.get(14..18)?.try_into().ok()?);
        if dib == 12 {
            return Some((le16(b, 18)?, le16(b, 20)?));
        }
        let w = i32::from_le_bytes(b.get(18..22)?.try_into().ok()?);
        let h = i32::from_le_bytes(b.get(22..26)?.try_into().ok()?);
        return Some((w.unsigned_abs(), h.unsigned_abs()));
    }
    None
}

/// Why an image is not shown, or None when it may go to the webview. A raster
/// format whose header gives no size is refused too: its pixel count is unknown.
fn image_refusal(b: &[u8], mime: &str) -> Option<String> {
    let Some((w, h)) = image_size(b) else {
        let raster = matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp");
        return raster.then(|| "Ukuran gambar tidak terbaca".to_string());
    };
    (w as u64 * h as u64 > MAX_IMAGE_PIXELS).then(|| format!("Gambar terlalu besar untuk ditampilkan ({w}×{h} px)"))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Image(&'static str),
    Binary,
}

fn image_mime(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

pub fn classify(name: &str, head: &[u8]) -> Kind {
    if let Some(m) = image_mime(name) {
        return Kind::Image(m);
    }
    let head = &head[..head.len().min(8192)];
    if head.contains(&0) {
        return Kind::Binary;
    }
    let lossy = String::from_utf8_lossy(head);
    let bad = lossy.chars().filter(|c| *c == '\u{FFFD}').count();
    // A multi-byte char cut at the 8 KiB boundary yields one replacement; the 1% rule tolerates it.
    if !head.is_empty() && bad * 100 > lossy.chars().count() {
        return Kind::Binary;
    }
    Kind::Text
}

fn truncate_utf8(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), false),
        Err(e) if e.error_len().is_none() => {
            (String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(), false)
        }
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), false),
    }
}

pub fn read_file(root: &Path, rel: &str) -> Result<FileContent, FsError> {
    let path = resolve(root, rel)?;
    if !path.is_file() {
        return Err(FsError::NotFound);
    }
    let size = std::fs::metadata(&path)?.len();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut f = std::fs::File::open(&path)?;
    let mut buf = Vec::new();
    f.by_ref().take(MAX_BYTES + 1).read_to_end(&mut buf)?;
    match classify(&name, &buf) {
        Kind::Binary => Ok(FileContent::Binary { size, reason: None }),
        Kind::Image(mime) => {
            if size > MAX_BYTES {
                return Ok(FileContent::Binary { size, reason: None });
            }
            if let Some(reason) = image_refusal(&buf, mime) {
                return Ok(FileContent::Binary { size, reason: Some(reason) });
            }
            let data_url = format!("data:{mime};base64,{}", STANDARD.encode(&buf));
            Ok(FileContent::Image { mime: mime.to_string(), data_url, size })
        }
        Kind::Text => {
            let truncated = buf.len() as u64 > MAX_BYTES;
            buf.truncate(MAX_BYTES as usize);
            // Cut at a char boundary: drop a trailing partial UTF-8 sequence.
            let (text, _) = truncate_utf8(&buf);
            Ok(FileContent::Text { text, truncated, size })
        }
    }
}

/// Size and modification time: lets the webview tell whether a cached image is current
/// without reading the file again.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileMeta {
    pub size: u64,
    /// Seconds and nanoseconds since the epoch, as text (no float rounding).
    pub mtime: String,
}

/// Most paths one `file_meta_many` call answers.
pub const MAX_META: usize = 64;

/// `None` for anything that is not a readable file inside the root (same check as `read_file`).
pub fn file_meta(root: &Path, rel: &str) -> Option<FileMeta> {
    let path = resolve(root, rel).ok()?;
    let m = std::fs::metadata(&path).ok()?;
    if !m.is_file() {
        return None;
    }
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(FileMeta { size: m.len(), mtime: format!("{}.{:09}", t.as_secs(), t.subsec_nanos()) })
}

pub fn file_meta_many(root: &Path, rels: &[String]) -> Vec<Option<FileMeta>> {
    rels.iter().take(MAX_META).map(|r| file_meta(root, r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_reports_files_inside_the_root_only() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("r");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.png"), png(2, 2)).unwrap();
        std::fs::write(d.path().join("secret.png"), png(2, 2)).unwrap();
        let rels: Vec<String> = ["a.png", "sub", "missing.png", "../secret.png"].iter().map(|s| s.to_string()).collect();
        let got = file_meta_many(&root, &rels);
        assert_eq!(got.len(), 4);
        let a = got[0].as_ref().unwrap();
        assert_eq!(a.size, png(2, 2).len() as u64);
        assert!(a.mtime.contains('.'));
        assert!(got[1].is_none() && got[2].is_none() && got[3].is_none());
        let many: Vec<String> = (0..MAX_META + 5).map(|_| "a.png".to_string()).collect();
        assert_eq!(file_meta_many(&root, &many).len(), MAX_META);
    }

    #[test]
    fn read_truncates_large_text_and_classifies() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("big.txt"), vec![b'a'; 6 * 1024 * 1024]).unwrap();
        match read_file(d.path(), "big.txt").unwrap() {
            FileContent::Text { text, truncated, size } => {
                assert!(truncated);
                assert_eq!(text.len() as u64, MAX_BYTES);
                assert_eq!(size, 6 * 1024 * 1024);
            }
            o => panic!("{o:?}"),
        }
        std::fs::write(d.path().join("p.png"), png(4, 4)).unwrap();
        match read_file(d.path(), "p.png").unwrap() {
            FileContent::Image { mime, data_url, .. } => {
                assert_eq!(mime, "image/png");
                assert!(data_url.starts_with("data:image/png;base64,"));
            }
            o => panic!("{o:?}"),
        }
        std::fs::write(d.path().join("x.bin"), [1, 2, 0, 3]).unwrap();
        assert!(matches!(read_file(d.path(), "x.bin").unwrap(), FileContent::Binary { size: 4, reason: None }));
    }

    #[test]
    fn truncation_cuts_at_char_boundary() {
        let d = tempfile::tempdir().unwrap();
        let mut v = vec![b'a'; MAX_BYTES as usize - 1];
        v.extend("é".as_bytes()); // 2 bytes straddling the cap
        v.extend(b"tail");
        std::fs::write(d.path().join("u.txt"), v).unwrap();
        match read_file(d.path(), "u.txt").unwrap() {
            FileContent::Text { text, truncated, .. } => {
                assert!(truncated);
                assert_eq!(text.len() as u64, MAX_BYTES - 1);
            }
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn big_image_is_binary_and_invalid_utf8_is_binary() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("b.jpg"), vec![1u8; MAX_BYTES as usize + 10]).unwrap();
        assert!(matches!(read_file(d.path(), "b.jpg").unwrap(), FileContent::Binary { .. }));
        assert_eq!(classify("a.dat", &[0xff, 0xfe, 0xfd, 0xfc]), Kind::Binary);
        assert_eq!(classify("a.rs", b"fn main() {}"), Kind::Text);
        assert_eq!(classify("a.svg", b"<svg/>"), Kind::Image("image/svg+xml"));
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        v.extend(w.to_be_bytes());
        v.extend(h.to_be_bytes());
        v.extend([8, 6, 0, 0, 0]);
        v
    }

    #[test]
    fn reads_image_sizes_from_headers() {
        assert_eq!(image_size(&png(640, 480)), Some((640, 480)));
        assert_eq!(image_size(b"GIF89a\x40\x01\xf0\x00"), Some((320, 240)));
        // SOI, APP0 (len 16), SOF0: precision, height 0x0100, width 0x0200.
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        j.extend([0u8; 14]);
        j.extend([0xFF, 0xFF, 0xC0, 0, 17, 8, 0x01, 0x00, 0x02, 0x00, 3]);
        assert_eq!(image_size(&j), Some((512, 256)));
        let mut x = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        x.extend([0x0F, 0x27, 0x00, 0x0F, 0x27, 0x00]);
        assert_eq!(image_size(&x), Some((10000, 10000)));
        let mut l = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f".to_vec();
        // 100 x 50: w-1 = 99, h-1 = 49 packed as 14 + 14 bits.
        let bits: u32 = 99 | (49 << 14);
        l.extend(bits.to_le_bytes());
        assert_eq!(image_size(&l), Some((100, 50)));
        let mut v8 = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
        v8.extend([0x20, 0x03, 0x58, 0x02]);
        assert_eq!(image_size(&v8), Some((800, 600)));
        let mut bmp = b"BM".to_vec();
        bmp.extend([0u8; 12]);
        bmp.extend(40u32.to_le_bytes());
        bmp.extend(30i32.to_le_bytes());
        bmp.extend((-20i32).to_le_bytes());
        assert_eq!(image_size(&bmp), Some((30, 20)));
        assert_eq!(image_size(b"<svg/>"), None);
        assert_eq!(image_size(&[0xFF, 0xD8, 0xFF]), None);
    }

    #[test]
    fn image_over_50_megapixels_is_refused() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("ok.png"), png(7000, 7000)).unwrap();
        assert!(matches!(read_file(d.path(), "ok.png").unwrap(), FileContent::Image { .. }));
        std::fs::write(d.path().join("bomb.png"), png(100_000, 100_000)).unwrap();
        match read_file(d.path(), "bomb.png").unwrap() {
            FileContent::Binary { reason: Some(r), .. } => assert!(r.contains("100000×100000")),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn raster_image_of_unknown_size_is_refused() {
        let d = tempfile::tempdir().unwrap();
        for name in ["a.png", "a.jpg", "a.gif", "a.webp"] {
            std::fs::write(d.path().join(name), [0x89, b'P', b'N', b'G', 0, 1]).unwrap();
            match read_file(d.path(), name).unwrap() {
                FileContent::Binary { reason: Some(r), .. } => assert_eq!(r, "Ukuran gambar tidak terbaca", "{name}"),
                o => panic!("{name}: {o:?}"),
            }
        }
        // SVG has no pixel size in a header and stays viewable.
        std::fs::write(d.path().join("a.svg"), b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        assert!(matches!(read_file(d.path(), "a.svg").unwrap(), FileContent::Image { .. }));
    }

    #[test]
    fn rejects_outside() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(read_file(d.path(), "../x"), Err(FsError::Outside | FsError::NotFound)));
    }

    #[cfg(unix)]
    #[test]
    fn reads_through_symlinks_and_reports_a_broken_one() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(d.path().join("o.txt"), "isi").unwrap();
        std::os::unix::fs::symlink(d.path().join("o.txt"), root.join("lnk")).unwrap();
        std::os::unix::fs::symlink("nowhere", root.join("broken")).unwrap();
        assert!(matches!(read_file(&root, "lnk").unwrap(), FileContent::Text { .. }));
        assert_eq!(read_file(&root, "broken").unwrap_err(), FsError::NotFound);
        assert!(file_meta(&root, "lnk").is_some());
    }
}
