use super::safe::{FsError, resolve};
use ignore::WalkBuilder;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub rel: String,
    pub is_dir: bool,
    /// The entry is itself a symbolic link (its target may be anywhere, or missing).
    pub is_link: bool,
    pub ignored: bool,
    pub hidden: bool,
}

fn rel_of(base: &Path, p: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn walk_names(dir: &Path, filtered: bool) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    let mut b = WalkBuilder::new(dir);
    b.max_depth(Some(1)).parents(true).git_ignore(filtered).git_global(false).git_exclude(filtered).hidden(filtered);
    b.filter_entry(|e| e.file_name() != ".git");
    for e in b.build().flatten() {
        if e.depth() == 1 {
            set.insert(e.file_name().to_string_lossy().into_owned());
        }
    }
    set
}

/// One level of `rel` under `root`. Folders first, then files, case-insensitive by name.
/// Git marks are not attached here: the UI asks `fs_git_status` once per root, so expanding
/// a folder never spawns git.
pub fn list_dir(root: &Path, rel: &str, show_ignored: bool) -> Result<Vec<Entry>, FsError> {
    let canon_root = root.canonicalize()?;
    let dir = resolve(root, rel)?;
    if !dir.is_dir() {
        return Err(FsError::NotFound);
    }
    let visible = walk_names(&dir, true);
    let all = if show_ignored { walk_names(&dir, false) } else { visible.clone() };
    let mut out = Vec::new();
    for name in all {
        let path = dir.join(&name);
        let is_dir = path.is_dir();
        let is_link = path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
        let shown = visible.contains(&name);
        let rel_path = rel_of(&canon_root, &path);
        out.push(Entry {
            hidden: name.starts_with('.'),
            ignored: !shown && show_ignored,
            name,
            rel: rel_path,
            is_dir,
            is_link,
        });
    }
    out.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

/// Every file under `root` (relative, `/`-separated), honoring ignore files. Returns (files, truncated).
pub fn list_files(root: &Path, cap: usize) -> (Vec<String>, bool) {
    let Ok(canon) = root.canonicalize() else {
        return (Vec::new(), false);
    };
    let mut files = Vec::new();
    let mut b = WalkBuilder::new(&canon);
    b.parents(true).git_global(false).hidden(false).follow_links(false);
    b.filter_entry(|e| e.file_name() != ".git");
    for e in b.build().flatten() {
        if e.file_type().is_some_and(|t| t.is_file()) {
            if files.len() >= cap {
                return (files, true);
            }
            files.push(rel_of(&canon, e.path()));
        }
    }
    (files, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_init(p: &Path) {
        let mut c = std::process::Command::new("git");
        c.arg("init").arg("-q").arg(p);
        assert!(c.status().unwrap().success());
    }

    #[test]
    fn lists_one_level_respecting_gitignore() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        git_init(r);
        std::fs::write(r.join(".gitignore"), "node_modules\n").unwrap();
        std::fs::write(r.join("a.ts"), "").unwrap();
        std::fs::write(r.join(".env"), "").unwrap();
        std::fs::create_dir_all(r.join("node_modules")).unwrap();
        std::fs::write(r.join("node_modules/x"), "").unwrap();
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::write(r.join("src/b.ts"), "").unwrap();
        let hidden = list_dir(r, "", false).unwrap();
        let names: Vec<_> = hidden.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["src", "a.ts"]);

        let all = list_dir(r, "", true).unwrap();
        let nm = all.iter().find(|e| e.name == "node_modules").unwrap();
        assert!(nm.ignored && nm.is_dir);
        let env = all.iter().find(|e| e.name == ".env").unwrap();
        assert!(env.hidden);
        assert!(all.iter().all(|e| e.name != ".git"));
        assert!(all.iter().any(|e| e.name == "src" && !e.ignored));

        let sub = list_dir(r, "src", false).unwrap();
        assert_eq!(sub[0].rel, "src/b.ts");
    }

    #[test]
    fn rejects_escape_and_carries_no_git_mark() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.ts"), "").unwrap();
        let l = list_dir(d.path(), "", false).unwrap();
        let json = serde_json::to_value(&l[0]).unwrap();
        assert!(json.get("git").is_none());
        assert_eq!(list_dir(d.path(), "..", false), Err(FsError::Outside));
    }

    #[test]
    fn list_files_includes_dotfiles_not_git() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".github")).unwrap();
        std::fs::create_dir_all(d.path().join(".git")).unwrap();
        std::fs::write(d.path().join(".github/ci.yml"), "").unwrap();
        std::fs::write(d.path().join(".git/HEAD"), "").unwrap();
        let (f, _) = list_files(d.path(), 100);
        assert_eq!(f, [".github/ci.yml"]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_listed_and_expandable() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("root");
        let out = d.path().join("out");
        std::fs::create_dir_all(r.join("real")).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        git_init(&r);
        std::fs::write(r.join("real/in.txt"), "x").unwrap();
        std::fs::write(r.join("file.txt"), "x").unwrap();
        std::fs::write(out.join("o.txt"), "x").unwrap();
        symlink("file.txt", r.join("lnk-file")).unwrap();
        symlink("real", r.join("lnk-dir")).unwrap();
        symlink(&out, r.join("lnk-out-dir")).unwrap();
        symlink(out.join("o.txt"), r.join("lnk-out-file")).unwrap();
        symlink("nowhere", r.join("lnk-broken")).unwrap();
        symlink(".", r.join("lnk-loop")).unwrap();

        let top = list_dir(&r, "", false).unwrap();
        let get = |n: &str| top.iter().find(|e| e.name == n).unwrap_or_else(|| panic!("{n} missing"));
        assert!(get("lnk-file").is_link && !get("lnk-file").is_dir);
        assert!(get("lnk-dir").is_link && get("lnk-dir").is_dir);
        assert!(get("lnk-out-dir").is_link && get("lnk-out-dir").is_dir);
        assert!(get("lnk-out-file").is_link && !get("lnk-out-file").is_dir);
        assert!(get("lnk-broken").is_link && !get("lnk-broken").is_dir);
        assert!(!get("real").is_link && !get("file.txt").is_link);

        let sub = list_dir(&r, "lnk-dir", false).unwrap();
        assert_eq!(sub[0].rel, "lnk-dir/in.txt");
        let sub = list_dir(&r, "lnk-out-dir", false).unwrap();
        assert_eq!(sub[0].rel, "lnk-out-dir/o.txt");
        // A loop lists one level at a time and never recurses by itself.
        assert!(list_dir(&r, "lnk-loop/lnk-loop", false).is_ok());
        assert_eq!(list_dir(&r, "lnk-dir/..", false), Err(FsError::Outside));
        let (files, _) = list_files(&r, 1000);
        assert!(files.iter().all(|f| !f.starts_with("lnk-dir/") && !f.starts_with("lnk-loop/")));
    }

    #[test]
    fn list_files_caps() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..30 {
            std::fs::write(d.path().join(format!("f{i}.txt")), "").unwrap();
        }
        let (f, t) = list_files(d.path(), 10);
        assert_eq!(f.len(), 10);
        assert!(t);
        let (f, t) = list_files(d.path(), 100);
        assert_eq!(f.len(), 30);
        assert!(!t);
    }
}
