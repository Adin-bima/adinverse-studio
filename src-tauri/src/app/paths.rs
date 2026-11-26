//! The one check every path command makes: a path is usable only when it is a
//! folder herdr already shows (checkout, repo root, pane folder) or inside one.
//! Symlinks and `..` are resolved first, so neither can leave a root, and a path
//! that cannot be resolved is refused.

use super::registry::Registry;
use crate::fs::FsError;
use std::path::{Path, PathBuf};

/// The canonical `path` when it is one of `roots` or inside one. Fails closed:
/// a missing path, an unreadable root or no roots at all is `Outside`.
pub fn canonical_in(path: &Path, roots: &[PathBuf]) -> Result<PathBuf, FsError> {
    let real = std::fs::canonicalize(path).map_err(|_| FsError::Outside)?;
    let inside = roots
        .iter()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        .any(|r| real.starts_with(&r));
    if inside { Ok(real) } else { Err(FsError::Outside) }
}

/// `canonical_in` for paths handed to other programs (git, opener, file
/// manager): on Windows the `\\?\` verbatim prefix is dropped when that is safe.
pub fn allowed_path(path: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    canonical_in(path, roots)
        .map(|p| dunce::simplified(&p).to_path_buf())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Ok when every path passes `allowed_path`; the first rejection otherwise.
pub fn allowed_all(paths: &[String], roots: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        allowed_path(Path::new(p), roots)?;
    }
    Ok(())
}

/// An explorer root: `canonical_in` against the folders of the live session views.
pub fn allowed_root(reg: &Registry, root: &str) -> Result<PathBuf, FsError> {
    canonical_in(Path::new(root), &reg.known_paths())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_known_roots_and_their_children_only() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        std::fs::create_dir_all(root.join(".hidden/sub")).unwrap();
        std::fs::create_dir_all(d.path().join("other")).unwrap();
        let roots = vec![root.clone()];
        let canon = std::fs::canonicalize(&root).unwrap();
        let simple = dunce::simplified(&canon).to_path_buf();
        assert_eq!(allowed_path(&root, &roots), Ok(simple.clone()));
        assert_eq!(allowed_path(&root.join(".hidden/sub"), &roots), Ok(simple.join(".hidden/sub")));
        assert!(allowed_path(&d.path().join("other"), &roots).is_err());
        assert!(allowed_path(&root.join("../other"), &roots).is_err(), "no escape via ..");
        assert!(allowed_path(&root.join("missing"), &roots).is_err());
        assert!(allowed_path(&root, &[]).is_err());
    }

    #[test]
    fn canonical_in_fails_closed() {
        let d = tempfile::tempdir().unwrap();
        let space = d.path().join("space");
        std::fs::create_dir_all(space.join("sub")).unwrap();
        std::fs::create_dir_all(d.path().join("other")).unwrap();
        let known = vec![space.clone()];
        let canon = std::fs::canonicalize(&space).unwrap();
        assert_eq!(canonical_in(&space, &known), Ok(canon.clone()));
        assert_eq!(canonical_in(&space.join("sub"), &known), Ok(canon.join("sub")));
        assert_eq!(canonical_in(&d.path().join("other"), &known), Err(FsError::Outside));
        assert_eq!(canonical_in(Path::new("/"), &known), Err(FsError::Outside));
        assert_eq!(canonical_in(&space.join("sub/../../other"), &known), Err(FsError::Outside));
        assert_eq!(canonical_in(&d.path().join("missing"), &known), Err(FsError::Outside));
        assert_eq!(canonical_in(&space, &[]), Err(FsError::Outside));
        assert_eq!(canonical_in(&space, &[PathBuf::from("/no/such")]), Err(FsError::Outside));
    }

    #[test]
    fn allowed_all_rejects_any_unknown_path() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        std::fs::create_dir_all(root.join("wt")).unwrap();
        std::fs::create_dir_all(d.path().join("other")).unwrap();
        let roots = vec![root.clone()];
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(allowed_all(&[], &roots), Ok(()));
        assert_eq!(allowed_all(&[s(&root), s(&root.join("wt"))], &roots), Ok(()));
        assert!(allowed_all(&[s(&root), s(&d.path().join("other"))], &roots).is_err());
        assert!(allowed_all(&["/".into()], &roots).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_out_of_root_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(d.path().join("secret")).unwrap();
        std::os::unix::fs::symlink(d.path().join("secret"), root.join("link")).unwrap();
        assert!(allowed_path(&root.join("link"), std::slice::from_ref(&root)).is_err());
        assert_eq!(canonical_in(&root.join("link"), &[root]), Err(FsError::Outside));
    }
}
