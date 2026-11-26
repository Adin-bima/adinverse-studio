use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File, OpenOptions};
use std::sync::atomic::{AtomicU64, Ordering};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Format version written into every data file (`version`). Readers ignore unknown fields
/// and map unknown states to an `Unknown` variant, so an older app can read a newer file.
pub const FILE_VERSION: u32 = 1;

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn set_aside(path: &Path) -> io::Result<()> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    fs::rename(path, sibling(path, &format!(".corrupt-{ts}-{n}")))
}

fn open_lock(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(sibling(path, ".lock"))
}

/// Ok(None) when the file does not exist; parse failure is InvalidData.
fn load<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Missing file gives the default. Unreadable or corrupt files give an error
/// and are left untouched (only `update_json` sets corrupt files aside).
pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let lock = match open_lock(path) {
        Ok(l) => l,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e),
    };
    lock.lock_shared()?;
    let result = load(path).map(Option::unwrap_or_default);
    let _ = lock.unlock();
    result
}

pub fn update_json<T: Serialize + DeserializeOwned + Default, R>(
    path: &Path,
    f: impl FnOnce(&mut T) -> R,
) -> io::Result<R> {
    update_json_with(path, || Some(T::default()), f).map(|(r, _)| r)
}

/// Modification time and size of a data file; `None` when it does not exist.
pub type Stamp = (std::time::SystemTime, u64);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// `update_json` with a choice for a corrupt file: `on_corrupt` gives the value to start
/// from (the corrupt file is then set aside) or `None` to fail with `InvalidData` and leave
/// the file alone. Also returns the file's stamp right after the write, taken under the lock.
pub fn update_json_with<T: Serialize + DeserializeOwned + Default, R>(
    path: &Path,
    on_corrupt: impl FnOnce() -> Option<T>,
    f: impl FnOnce(&mut T) -> R,
) -> io::Result<(R, Option<Stamp>)> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let lock = open_lock(path)?;
    lock.lock()?;
    let result = (|| {
        let mut value: T = match load(path) {
            Ok(v) => v.unwrap_or_default(),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => match on_corrupt() {
                Some(v) => {
                    set_aside(path)?;
                    v
                }
                None => return Err(e),
            },
            Err(e) => return Err(e),
        };
        let out = f(&mut value);
        let tmp = sibling(path, ".tmp");
        let mut file = File::create(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(&value).map_err(io::Error::other)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok((out, stamp(path)))
    })();
    let _ = lock.unlock();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, Default, Debug)]
    struct Doc {
        items: Vec<u32>,
    }

    #[test]
    fn concurrent_updates_keep_all() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.json");
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let p = path.clone();
                std::thread::spawn(move || {
                    update_json::<Doc, _>(&p, |d| d.items.push(i)).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let mut doc: Doc = read_json(&path).unwrap();
        doc.items.sort();
        assert_eq!(doc.items, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn corrupt_file_errors_on_read_then_set_aside_on_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.json");
        fs::write(&path, "{oops").unwrap();
        assert!(read_json::<Doc>(&path).is_err());
        assert!(path.exists(), "read must not move the file");
        update_json::<Doc, _>(&path, |d| d.items.push(1)).unwrap();
        let aside = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .count();
        assert_eq!(aside, 1);
        assert_eq!(read_json::<Doc>(&path).unwrap().items, vec![1]);
    }

    #[test]
    fn corrupt_file_can_fail_the_update_or_start_from_a_given_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.json");
        fs::write(&path, "{oops").unwrap();
        let e = update_json_with::<Doc, _>(&path, || None, |d| d.items.push(1)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{oops", "left alone");
        let ((), st) = update_json_with::<Doc, _>(&path, || Some(Doc { items: vec![7] }), |d| d.items.push(8)).unwrap();
        assert_eq!(read_json::<Doc>(&path).unwrap().items, vec![7, 8]);
        assert_eq!(st, stamp(&path));
        assert!(st.is_some());
    }

    #[test]
    fn missing_file_is_default_and_io_error_aborts_update() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_json::<Doc>(&dir.path().join("none.json")).unwrap().items.is_empty());
        // a directory at the data path: read fails (not NotFound), update must not clobber it
        let path = dir.path().join("d.json");
        fs::create_dir(&path).unwrap();
        assert!(update_json::<Doc, _>(&path, |d| d.items.push(1)).is_err());
        assert!(path.is_dir());
    }
}
