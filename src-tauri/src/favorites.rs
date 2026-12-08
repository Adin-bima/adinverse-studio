//! Favorite-space lock: a favorite whose work is not done keeps its folder from being
//! cleaned up. Read straight from `state.json`, so callers (CLI, MCP) work without the app.

use crate::app::persist::{FavSpace, Persisted, STATE_FILE};
use std::io;
use std::path::{Component, Path, PathBuf};

/// `p` resolved (`canonicalize`) when it exists, otherwise cleaned lexically
/// (`.`, `..`, trailing slash), so `/a/wt/` and `/a/x/../wt` compare equal to `/a/wt`.
pub fn normalize(p: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(p) {
        return c;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn fav_path(f: &FavSpace) -> Option<PathBuf> {
    f.path.as_deref().map(|p| normalize(Path::new(p)))
}

/// Favorites not done whose folder is `target` or inside it: removing `target`
/// would remove them too. Entries without a folder cannot be matched and are skipped.
pub fn locking<'a>(favs: &'a [FavSpace], target: &Path) -> Vec<&'a FavSpace> {
    let t = normalize(target);
    favs.iter()
        .filter(|f| !f.done)
        .filter(|f| fav_path(f).is_some_and(|p| p.starts_with(&t)))
        .collect()
}

/// The favorite whose folder is `target` or its nearest parent (longest path).
pub fn owner<'a>(favs: &'a [FavSpace], target: &Path) -> Option<&'a FavSpace> {
    let t = normalize(target);
    favs.iter()
        .filter_map(|f| fav_path(f).filter(|p| t.starts_with(p)).map(|p| (p.components().count(), f)))
        .max_by_key(|(n, _)| *n)
        .map(|(_, f)| f)
}

/// Favorite spaces from `data_dir/state.json`. No file gives an empty list; a file that
/// does not parse is an error (unlike `persist::load`, which falls back to defaults).
pub fn load_favs(data_dir: &Path) -> io::Result<Vec<FavSpace>> {
    let bytes = match std::fs::read(data_dir.join(STATE_FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let p: Persisted = serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(p.favorite_spaces)
}

/// The favorite owning `path`, handed to `emit` (which tells the GUI to mark it done).
/// No favorite: `bukan favorit: <path>`. State unreadable: that error.
pub fn mark_done_via(
    data_dir: &Path,
    path: &str,
    emit: impl FnOnce(&FavSpace) -> Result<(), String>,
) -> Result<FavSpace, String> {
    let favs = load_favs(data_dir).map_err(|e| format!("state tidak terbaca: {e}"))?;
    let fav = owner(&favs, Path::new(path)).cloned().ok_or_else(|| format!("bukan favorit: {path}"))?;
    emit(&fav)?;
    Ok(fav)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fav(session: &str, path: Option<&str>, done: bool) -> FavSpace {
        FavSpace {
            session: session.into(),
            workspace_id: "w".into(),
            label: format!("L-{session}"),
            path: path.map(Into::into),
            done,
        }
    }

    #[test]
    fn normalize_trailing_slash_and_dots() {
        assert_eq!(normalize(Path::new("/nonexistent-fav/b/")), PathBuf::from("/nonexistent-fav/b"));
        assert_eq!(normalize(Path::new("/nonexistent-fav/x/../b")), PathBuf::from("/nonexistent-fav/b"));
        assert_eq!(normalize(Path::new("/nonexistent-fav/./b")), PathBuf::from("/nonexistent-fav/b"));
    }

    #[test]
    fn locking_same_and_inside() {
        let favs = [fav("s", Some("/nonexistent-fav/r/wt"), false)];
        assert_eq!(locking(&favs, Path::new("/nonexistent-fav/r/wt")).len(), 1);
        assert_eq!(locking(&favs, Path::new("/nonexistent-fav/r/wt/")).len(), 1);
        assert_eq!(locking(&favs, Path::new("/nonexistent-fav/r")).len(), 1);
        assert!(locking(&favs, Path::new("/nonexistent-fav/r/wt2")).is_empty());
        assert!(locking(&favs, Path::new("/nonexistent-fav/r/wt/sub")).is_empty());
    }

    #[test]
    fn done_and_pathless_never_lock() {
        let favs = [fav("a", Some("/nonexistent-fav/r/wt"), true), fav("b", None, false)];
        assert!(locking(&favs, Path::new("/nonexistent-fav/r/wt")).is_empty());
        assert!(locking(&favs, Path::new("/")).is_empty());
    }

    #[test]
    fn any_active_locks() {
        let favs = [fav("a", Some("/nonexistent-fav/r/wt"), true), fav("b", Some("/nonexistent-fav/r/wt"), false)];
        let got = locking(&favs, Path::new("/nonexistent-fav/r/wt"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].session, "b");
    }

    #[test]
    fn owner_picks_deepest() {
        let favs = [fav("a", Some("/nonexistent-fav/r"), false), fav("b", Some("/nonexistent-fav/r/wt"), false)];
        assert_eq!(owner(&favs, Path::new("/nonexistent-fav/r/wt/src")).unwrap().session, "b");
        assert_eq!(owner(&favs, Path::new("/nonexistent-fav/r/other")).unwrap().session, "a");
        assert!(owner(&favs, Path::new("/nonexistent-fav/x")).is_none());
    }

    #[test]
    fn mark_done_via_finds_owner_or_says_not_favorite() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(STATE_FILE),
            r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w","label":"K","path":"/nonexistent-fav/r/wt"}]}"#,
        )
        .unwrap();
        let mut emitted = None;
        let fav = mark_done_via(dir.path(), "/nonexistent-fav/r/wt/src", |f| {
            emitted = Some(f.workspace_id.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(fav.label, "K");
        assert_eq!(emitted.as_deref(), Some("w"));
        let err = mark_done_via(dir.path(), "/nonexistent-fav/x", |_| panic!("no emit")).unwrap_err();
        assert_eq!(err, "bukan favorit: /nonexistent-fav/x");
    }

    #[test]
    fn load_favs_missing_ok_corrupt_err() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_favs(dir.path()).unwrap().is_empty());
        std::fs::write(
            dir.path().join(crate::app::persist::STATE_FILE),
            r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w","path":"/p"}]}"#,
        )
        .unwrap();
        assert_eq!(load_favs(dir.path()).unwrap().len(), 1);
        std::fs::write(dir.path().join(crate::app::persist::STATE_FILE), "{").unwrap();
        assert!(load_favs(dir.path()).is_err());
    }
}
