//! Clipboard snapshot for terminal paste: copied files, text, or a screenshot saved as a PNG.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::Manager;

/// Largest PNG kept; a bigger screenshot is refused instead of filling the cache.
pub const MAX_PNG_BYTES: usize = 25 * 1024 * 1024;
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const MAX_FILES: usize = 200;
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
        return Err("clipboard image has an invalid size".into());
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Deletes pasted PNGs older than `max_age`, then the oldest beyond `max_files`.
pub fn prune(dir: &Path, now: SystemTime, max_age: Duration, max_files: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with(PREFIX) && n.ends_with(".png")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (i, (mtime, path)) in files.iter().enumerate() {
        let old = now.duration_since(*mtime).is_ok_and(|d| d > max_age);
        if old || i >= max_files {
            let _ = fs::remove_file(path);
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
        return Err(format!("clipboard image is larger than {} MB", max_bytes / (1024 * 1024)));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    prune(dir, SystemTime::now(), MAX_AGE, MAX_FILES.saturating_sub(1));
    let name = paste_filename(stamp, |n| dir.join(n).exists());
    let path = dir.join(name);
    fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(path)
}

fn read_snapshot(dir: &Path) -> Result<Snapshot, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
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
        prune(dir.path(), now, MAX_AGE, 2);
        let mut left: Vec<String> =
            fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["notes.txt", "paste-c.png", "paste-d.png"]);
    }
}
