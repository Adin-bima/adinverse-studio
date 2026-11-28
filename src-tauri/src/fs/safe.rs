use serde::{Serialize, Serializer};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    Outside,
    NotFound,
    Io(String),
    TooLarge,
}

impl std::fmt::Display for FsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FsError::Outside => f.write_str("path di luar folder space"),
            FsError::NotFound => f.write_str("file tidak ditemukan"),
            FsError::Io(m) => write!(f, "gagal membaca: {m}"),
            FsError::TooLarge => f.write_str("file terlalu besar"),
        }
    }
}

impl std::error::Error for FsError {}

impl Serialize for FsError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl From<std::io::Error> for FsError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::NotFound {
            FsError::NotFound
        } else {
            FsError::Io(e.to_string())
        }
    }
}

/// Join `rel` onto the canonical `root` and require it to exist. Empty `rel` means the root
/// itself. The check is lexical: `rel` must hold only plain names (no `..`, no absolute path),
/// so a symlink inside the root that points elsewhere stays reachable, as in an editor
/// sidebar; the user made that link. A broken link resolves too (it exists as an entry).
/// The returned path is `root/rel`, not the link's target.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, FsError> {
    let canon_root = root.canonicalize()?;
    if rel.is_empty() {
        return Ok(canon_root);
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() || rel_path.has_root() {
        return Err(FsError::Outside);
    }
    let mut joined = canon_root;
    for c in rel_path.components() {
        match c {
            Component::Normal(n) => joined.push(n),
            Component::CurDir => {}
            _ => return Err(FsError::Outside),
        }
    }
    joined.symlink_metadata()?;
    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escape_and_absolute() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("r")).unwrap();
        let root = d.path().join("r");
        assert!(matches!(resolve(&root, "../x"), Err(FsError::Outside) | Err(FsError::NotFound)));
        std::fs::write(d.path().join("secret"), "s").unwrap();
        assert!(matches!(resolve(&root, "../secret"), Err(FsError::Outside)));
        assert!(matches!(
            resolve(&root, d.path().join("secret").to_str().unwrap()),
            Err(FsError::Outside)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn allows_symlink_out_of_root_but_not_dotdot_through_it() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("r")).unwrap();
        std::fs::write(d.path().join("secret"), "s").unwrap();
        std::os::unix::fs::symlink("../secret", d.path().join("r/link")).unwrap();
        std::os::unix::fs::symlink("nowhere", d.path().join("r/broken")).unwrap();
        let root = d.path().join("r");
        let canon = root.canonicalize().unwrap();
        assert_eq!(resolve(&root, "link").unwrap(), canon.join("link"));
        assert_eq!(resolve(&root, "broken").unwrap(), canon.join("broken"));
        assert_eq!(resolve(&root, "link/../x"), Err(FsError::Outside));
    }

    #[test]
    fn empty_is_root_and_inside_ok() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("a")).unwrap();
        assert_eq!(resolve(d.path(), "").unwrap(), d.path().canonicalize().unwrap());
        assert!(resolve(d.path(), "a").is_ok());
        assert_eq!(resolve(d.path(), "nope"), Err(FsError::NotFound));
    }

    #[test]
    fn error_serializes_indonesian() {
        assert_eq!(serde_json::to_string(&FsError::Outside).unwrap(), "\"path di luar folder space\"");
    }
}
