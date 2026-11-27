//! Clipboard snapshot for terminal paste: copied files, text, or a screenshot saved as a PNG.

use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::Manager;

/// Largest PNG kept; a bigger screenshot is refused instead of filling the cache.
pub const MAX_PNG_BYTES: usize = 25 * 1024 * 1024;
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const MAX_FILES: usize = 200;
/// Total size of the pasted PNGs kept; the oldest go first.
const MAX_TOTAL_BYTES: u64 = 500 * 1024 * 1024;
/// Names tried before giving up on a free one.
const MAX_NAME_TRIES: usize = 1000;
const PREFIX: &str = "paste-";

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Snapshot {
    pub files: Vec<String>,
    pub text: Option<String>,
    pub image: Option<String>,
}

/// `paste-YYYYMMDD-HHMMSS.png`, with `-N` appended when the name is taken.
pub fn paste_filename(stamp: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = format!("{PREFIX}{stamp}");
    let mut name = format!("{base}.png");
    let mut n = 1;
    while taken(&name) {
        name = format!("{base}-{n}.png");
        n += 1;
    }
    name
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return Err("Ukuran gambar tidak valid".into());
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|_| "Gambar tidak bisa dikodekan".to_string())?;
    w.write_image_data(rgba).map_err(|_| "Gambar tidak bisa dikodekan".to_string())?;
    w.finish().map_err(|_| "Gambar tidak bisa dikodekan".to_string())?;
    Ok(out)
}

/// Deletes pasted PNGs older than `max_age`, then the oldest beyond `max_files` or `max_bytes` in total.
pub fn prune(dir: &Path, now: SystemTime, max_age: Duration, max_files: usize, max_bytes: u64) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with(PREFIX) && n.ends_with(".png")
        })
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut kept_bytes = 0u64;
    for (i, (mtime, len, path)) in files.iter().enumerate() {
        let old = now.duration_since(*mtime).is_ok_and(|d| d > max_age);
        if old || i >= max_files || kept_bytes.saturating_add(*len) > max_bytes {
            let _ = fs::remove_file(path);
        } else {
            kept_bytes += len;
        }
    }
}

/// Writes the screenshot into `dir` and returns its path; prunes the directory first.
pub fn save_png(
    dir: &Path,
    stamp: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    max_bytes: usize,
) -> Result<PathBuf, String> {
    let png = encode_png(width, height, rgba)?;
    if png.len() > max_bytes {
        return Err(format!("Gambar di clipboard lebih dari {} MB", max_bytes / (1024 * 1024)));
    }
    fs::create_dir_all(dir).map_err(|_| SAVE_FAILED.to_string())?;
    let room = MAX_TOTAL_BYTES.saturating_sub(png.len() as u64);
    prune(dir, SystemTime::now(), MAX_AGE, MAX_FILES.saturating_sub(1), room);
    write_new(dir, stamp, &png)
}

const SAVE_FAILED: &str = "Gambar tidak bisa disimpan";

/// Creates the PNG with `create_new`, so an existing file or symlink is never opened or followed;
/// a taken name moves on to the next `-N` suffix.
fn write_new(dir: &Path, stamp: &str, png: &[u8]) -> Result<PathBuf, String> {
    let mut taken = HashSet::new();
    for _ in 0..MAX_NAME_TRIES {
        let name = paste_filename(stamp, |n| taken.contains(n));
        let path = dir.join(&name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if f.write_all(png).is_err() {
                    drop(f);
                    let _ = fs::remove_file(&path);
                    return Err(SAVE_FAILED.into());
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                taken.insert(name);
            }
            Err(_) => return Err(SAVE_FAILED.into()),
        }
    }
    Err(SAVE_FAILED.into())
}

const CLIPBOARD_UNREADABLE: &str = "Clipboard tidak bisa dibaca";

fn read_snapshot(dir: &Path) -> Result<Snapshot, String> {
    let mut cb = arboard::Clipboard::new().map_err(|_| CLIPBOARD_UNREADABLE.to_string())?;
    let mut snap = Snapshot::default();
    if let Ok(files) = cb.get().file_list() {
        snap.files = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    }
    if snap.files.is_empty() {
        snap.text = cb.get_text().ok().filter(|t| !t.is_empty());
    }
    if snap.files.is_empty() && snap.text.is_none() {
        if let Ok(img) = cb.get_image() {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
            let p = save_png(dir, &stamp, img.width as u32, img.height as u32, &img.bytes, MAX_PNG_BYTES)?;
            snap.image = Some(p.to_string_lossy().into_owned());
        }
    }
    Ok(snap)
}

#[tauri::command]
pub async fn clipboard_paste_snapshot(app: tauri::AppHandle) -> Result<Snapshot, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("pastes");
    tokio::task::spawn_blocking(move || read_snapshot(&dir)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn filename_is_stamped_and_deduplicated() {
        assert_eq!(paste_filename("20261127-101500", |_| false), "paste-20261127-101500.png");
        let taken = |n: &str| n == "paste-1.png" || n == "paste-1-1.png";
        assert_eq!(paste_filename("1", taken), "paste-1-2.png");
    }

    #[test]
    fn saves_a_decodable_png() {
        let dir = tempfile::tempdir().unwrap();
        let rgba = vec![255u8; 2 * 3 * 4];
        let p = save_png(dir.path(), "20261127-101500", 2, 3, &rgba, MAX_PNG_BYTES).unwrap();
        assert_eq!(p.file_name().unwrap(), "paste-20261127-101500.png");
        let bytes = fs::read(&p).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let dec = png::Decoder::new(std::io::Cursor::new(bytes));
        let r = dec.read_info().unwrap();
        assert_eq!((r.info().width, r.info().height), (2, 3));
        let again = save_png(dir.path(), "20261127-101500", 2, 3, &rgba, MAX_PNG_BYTES).unwrap();
        assert_ne!(p, again);
    }

    #[test]
    fn refuses_bad_size_and_oversize() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save_png(dir.path(), "s", 2, 2, &[0; 3], MAX_PNG_BYTES).is_err());
        assert!(save_png(dir.path(), "s", 0, 0, &[], MAX_PNG_BYTES).is_err());
        assert!(save_png(dir.path(), "s", 2, 2, &[7; 16], 10).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn errors_are_indonesian() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(save_png(dir.path(), "s", 2, 2, &[0; 3], MAX_PNG_BYTES).unwrap_err(), "Ukuran gambar tidak valid");
        let mut x = 12345u32;
        let noise: Vec<u8> = (0..1200 * 1000 * 4)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x >> 24) as u8
            })
            .collect();
        let err = save_png(dir.path(), "s", 1200, 1000, &noise, 3 * 1024 * 1024).unwrap_err();
        assert_eq!(err, "Gambar di clipboard lebih dari 3 MB");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert_eq!(CLIPBOARD_UNREADABLE, "Clipboard tidak bisa dibaca");
    }

    #[test]
    fn never_overwrites_an_existing_name() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("paste-s.png");
        fs::write(&existing, b"keep").unwrap();
        let p = write_new(dir.path(), "s", b"new").unwrap();
        assert_eq!(p.file_name().unwrap(), "paste-s-1.png");
        assert_eq!(fs::read(&existing).unwrap(), b"keep");
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_planted_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("victim");
        std::os::unix::fs::symlink(&target, dir.path().join("paste-s.png")).unwrap();
        let p = write_new(dir.path(), "s", b"new").unwrap();
        assert_eq!(p.file_name().unwrap(), "paste-s-1.png");
        assert!(!target.exists());
    }

    #[test]
    fn prune_caps_total_bytes_oldest_first() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        for (name, age) in [("paste-a.png", 300), ("paste-b.png", 200), ("paste-c.png", 100)] {
            fs::write(dir.path().join(name), [0u8; 10]).unwrap();
            File::options().write(true).open(dir.path().join(name)).unwrap().set_modified(now - Duration::from_secs(age)).unwrap();
        }
        prune(dir.path(), now, MAX_AGE, 200, 25);
        let mut left: Vec<String> =
            fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["paste-b.png", "paste-c.png"]);
    }

    fn touch(dir: &Path, name: &str, age_secs: u64, now: SystemTime) {
        let f = File::create(dir.join(name)).unwrap();
        f.set_modified(now - Duration::from_secs(age_secs)).unwrap();
    }

    #[test]
    fn prune_drops_old_then_excess_and_spares_others() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        touch(dir.path(), "paste-a.png", 10 * 24 * 3600, now);
        touch(dir.path(), "paste-b.png", 300, now);
        touch(dir.path(), "paste-c.png", 200, now);
        touch(dir.path(), "paste-d.png", 100, now);
        touch(dir.path(), "notes.txt", 10 * 24 * 3600, now);
        prune(dir.path(), now, MAX_AGE, 2, u64::MAX);
        let mut left: Vec<String> =
            fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["notes.txt", "paste-c.png", "paste-d.png"]);
    }
}
