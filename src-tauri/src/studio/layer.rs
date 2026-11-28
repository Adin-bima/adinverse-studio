//! Resolusi lapisan project per folder: cari STUDIO.md untuk sebuah cwd.

use std::path::{Component, Path, PathBuf};

use super::project::{parse_studio, Frontmatter, ProjectLayer, STUDIO_FILE};
use super::settings::TeamSettings;

const MAX_STUDIO_BYTES: u64 = 256 * 1024;

/// Leluhur terdekat (termasuk `cwd`) yang punya `.git` (folder atau file).
pub fn repo_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

fn normalize(p: &Path) -> PathBuf {
    if let Ok(c) = p.canonicalize() {
        return c;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Worktree tertaut -> checkout utama; selain itu `root` sendiri.
pub fn main_checkout(root: &Path) -> PathBuf {
    let dot_git = root.join(".git");
    if !dot_git.is_file() {
        return root.to_path_buf();
    }
    let resolved = (|| {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let gitdir = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("gitdir:"))?
            .trim();
        let gitdir = root.join(gitdir);
        let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
        let common = normalize(&gitdir.join(common.trim()));
        common.parent().map(Path::to_path_buf)
    })();
    resolved.unwrap_or_else(|| root.to_path_buf())
}

/// Kunci untuk `project_files` dan `project_config_dirs`.
pub fn repo_key(cwd: &Path) -> Option<String> {
    let root = repo_root(cwd)?;
    Some(main_checkout(&root).to_string_lossy().into_owned())
}

/// Rewrites every `project_files` / `project_config_dirs` key to its main checkout
/// (`repo_key`); a key outside a git repo is an error and leaves `s` unchanged.
pub fn normalize_project_keys(s: &mut TeamSettings) -> Result<(), String> {
    fn map(src: &std::collections::BTreeMap<String, String>) -> Result<std::collections::BTreeMap<String, String>, String> {
        let mut out = std::collections::BTreeMap::new();
        for (k, v) in src {
            let p = Path::new(k.trim());
            let key = if p.is_absolute() { repo_key(p) } else { None }
                .ok_or_else(|| format!("{k} bukan repo git"))?;
            out.insert(key, v.clone());
        }
        Ok(out)
    }
    let files = map(&s.project_files)?;
    let dirs = map(&s.project_config_dirs)?;
    let mut allow: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (k, v) in &s.auto_allow {
        let p = Path::new(k.trim());
        let key = if p.is_absolute() { repo_key(p) } else { None }
            .ok_or_else(|| format!("{k} bukan repo git"))?;
        let e = allow.entry(key).or_default();
        for t in v {
            if !e.contains(t) {
                e.push(t.clone());
            }
        }
    }
    s.project_files = files;
    s.project_config_dirs = dirs;
    s.auto_allow = allow;
    Ok(())
}

pub fn find_studio(cwd: &Path, s: &TeamSettings) -> Option<PathBuf> {
    let root = repo_root(cwd)?;
    let main = main_checkout(&root);
    if let Some(p) = s.project_files.get(main.to_string_lossy().as_ref()) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    [root.join(STUDIO_FILE), main.join(STUDIO_FILE)]
        .into_iter()
        .find(|p| p.is_file())
}

fn unreadable(path: &Path, reason: &str) -> ProjectLayer {
    ProjectLayer {
        path: path.to_path_buf(),
        base: path.parent().map(Path::to_path_buf).unwrap_or_default(),
        front: Frontmatter::default(),
        sections: Default::default(),
        errors: vec![format!("STUDIO.md tidak bisa dibaca: {reason}")],
        warnings: Vec::new(),
    }
}

pub fn load_layer(cwd: &Path, s: &TeamSettings) -> Option<ProjectLayer> {
    Some(load_file(&find_studio(cwd, s)?))
}

/// Reads and parses one STUDIO.md; a file that cannot be read becomes a layer with an error.
pub fn load_file(path: &Path) -> ProjectLayer {
    let size = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) => return unreadable(path, &e.to_string()),
    };
    if size > MAX_STUDIO_BYTES {
        return unreadable(path, "ukuran melebihi 256 KB");
    }
    match std::fs::read_to_string(path) {
        Ok(text) => parse_studio(&text, path),
        Err(e) => unreadable(path, &e.to_string()),
    }
}

pub fn config_dir_for(cwd: &Path, s: &TeamSettings) -> Option<PathBuf> {
    let key = repo_key(cwd)?;
    s.project_config_dirs.get(&key).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const DOC: &str = "---\nversion: 1\n---\n## Definisi selesai\nok\n";

    fn canon(p: &Path) -> PathBuf {
        p.canonicalize().unwrap()
    }

    #[test]
    fn finds_root_studio() {
        let t = tempfile::tempdir().unwrap();
        let repo = canon(t.path()).join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src/a")).unwrap();
        fs::write(repo.join("STUDIO.md"), DOC).unwrap();
        let layer = load_layer(&repo.join("src/a"), &TeamSettings::default()).unwrap();
        assert_eq!(layer.path, repo.join("STUDIO.md"));
        assert!(layer.errors.is_empty());
    }

    #[test]
    fn registered_path_wins() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let repo = base.join("repo");
        let docs = base.join("docs-repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&docs).unwrap();
        fs::write(repo.join("STUDIO.md"), DOC).unwrap();
        fs::write(docs.join("STUDIO.md"), DOC).unwrap();
        let mut s = TeamSettings::default();
        s.project_files.insert(
            repo.to_string_lossy().into_owned(),
            docs.join("STUDIO.md").to_string_lossy().into_owned(),
        );
        let layer = load_layer(&repo, &s).unwrap();
        assert_eq!(layer.path, docs.join("STUDIO.md"));
    }

    #[test]
    fn linked_worktree_maps_to_main_checkout() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let repo = base.join("repo");
        let wt = base.join("wt");
        let admin = repo.join(".git/worktrees/wt");
        fs::create_dir_all(&admin).unwrap();
        fs::create_dir_all(wt.join("sub")).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        fs::write(admin.join("commondir"), "../..\n").unwrap();
        let key = repo.to_string_lossy().into_owned();
        assert_eq!(repo_key(&wt.join("sub")).unwrap(), key);

        let docs = base.join("docs-repo");
        fs::create_dir_all(&docs).unwrap();
        fs::write(docs.join("STUDIO.md"), DOC).unwrap();
        let mut s = TeamSettings::default();
        s.project_files
            .insert(key.clone(), docs.join("STUDIO.md").to_string_lossy().into_owned());
        s.project_config_dirs.insert(key, "/cfg/x".into());
        let sub = wt.join("sub");
        assert_eq!(find_studio(&sub, &s).unwrap(), docs.join("STUDIO.md"));
        assert_eq!(config_dir_for(&sub, &s).unwrap(), PathBuf::from("/cfg/x"));
    }

    #[test]
    fn normalize_keys_maps_to_main_checkout() {
        let t = tempfile::tempdir().unwrap();
        let base = canon(t.path());
        let repo = base.join("repo");
        let wt = base.join("wt");
        let admin = repo.join(".git/worktrees/wt");
        fs::create_dir_all(&admin).unwrap();
        fs::create_dir_all(wt.join("sub")).unwrap();
        fs::create_dir_all(repo.join("pkg")).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        fs::write(admin.join("commondir"), "../..\n").unwrap();
        let key = repo.to_string_lossy().into_owned();

        let mut s = TeamSettings::default();
        s.project_files.insert(wt.join("sub").to_string_lossy().into_owned(), "/a/STUDIO.md".into());
        s.project_config_dirs.insert(format!("{}/", repo.join("pkg").display()), "/cfg/x".into());
        s.auto_allow.insert(wt.to_string_lossy().into_owned(), vec!["push".into()]);
        s.auto_allow.insert(repo.to_string_lossy().into_owned(), vec!["push".into(), "open-pr".into()]);
        normalize_project_keys(&mut s).unwrap();
        assert_eq!(s.auto_allow.len(), 1);
        assert_eq!(s.auto_allow[&key], vec!["push".to_string(), "open-pr".to_string()]);
        assert_eq!(s.project_files.keys().collect::<Vec<_>>(), vec![&key]);
        assert_eq!(s.project_files[&key], "/a/STUDIO.md");
        assert_eq!(s.project_config_dirs.keys().collect::<Vec<_>>(), vec![&key]);
    }

    #[test]
    fn normalize_keys_rejects_non_repo() {
        let mut s = TeamSettings::default();
        s.project_files.insert("/nonexistent-zzz/a".into(), "/a/STUDIO.md".into());
        let err = normalize_project_keys(&mut s).unwrap_err();
        assert!(err.contains("bukan repo git"), "{err}");
        let mut s = TeamSettings::default();
        s.project_config_dirs.insert("/nonexistent-zzz/a".into(), "/cfg".into());
        assert!(normalize_project_keys(&mut s).is_err());
    }

    #[test]
    fn no_repo_no_layer() {
        let t = tempfile::tempdir().unwrap();
        // tempdir bisa berada di dalam repo git; pakai cek langsung pada folder tanpa .git
        // hanya bila tidak ada leluhur ber-.git.
        if repo_root(t.path()).is_none() {
            assert!(load_layer(t.path(), &TeamSettings::default()).is_none());
        }
        assert!(repo_key(Path::new("/nonexistent-zzz/a")).is_none());
    }

    #[test]
    fn oversized_file_gives_error_layer() {
        let t = tempfile::tempdir().unwrap();
        let repo = canon(t.path()).join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join("STUDIO.md"), "x".repeat(257 * 1024)).unwrap();
        let layer = load_layer(&repo, &TeamSettings::default()).unwrap();
        assert!(layer.errors[0].starts_with("STUDIO.md tidak bisa dibaca:"));
    }
}
