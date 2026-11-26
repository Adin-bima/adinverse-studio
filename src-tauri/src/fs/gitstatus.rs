use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitMark {
    #[serde(rename = "M")]
    Modified,
    #[serde(rename = "A")]
    Added,
    #[serde(rename = "U")]
    Untracked,
    #[serde(rename = "D")]
    Deleted,
    #[serde(rename = "R")]
    Renamed,
    #[serde(rename = "C")]
    Conflicted,
}

fn mark_for(x: u8, y: u8) -> Option<GitMark> {
    if x == b'?' && y == b'?' {
        return Some(GitMark::Untracked);
    }
    if x == b'!' {
        return None;
    }
    let conflict = x == b'U' || y == b'U' || (x == b'A' && y == b'A') || (x == b'D' && y == b'D');
    if conflict {
        return Some(GitMark::Conflicted);
    }
    if x == b'R' || y == b'R' || x == b'C' || y == b'C' {
        return Some(GitMark::Renamed);
    }
    if x == b'D' || y == b'D' {
        return Some(GitMark::Deleted);
    }
    if x == b'A' || y == b'A' {
        return Some(GitMark::Added);
    }
    if x == b'M' || y == b'M' || x == b'T' || y == b'T' {
        return Some(GitMark::Modified);
    }
    None
}

/// Parse `git status --porcelain=v1 -z` output. Directory entries (untracked dirs) lose their trailing slash.
pub fn parse_porcelain_z(out: &[u8]) -> HashMap<String, GitMark> {
    let mut map = HashMap::new();
    let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(rec) = parts.next() {
        if rec.len() < 4 {
            continue;
        }
        let (x, y) = (rec[0], rec[1]);
        let path = String::from_utf8_lossy(&rec[3..]).trim_end_matches('/').to_string();
        // Rename/copy records are followed by the original path.
        if x == b'R' || x == b'C' || y == b'R' || y == b'C' {
            parts.next();
        }
        if let Some(m) = mark_for(x, y) {
            map.insert(path, m);
        }
    }
    map
}

fn gate() -> &'static Semaphore {
    static GATE: OnceLock<Semaphore> = OnceLock::new();
    GATE.get_or_init(|| Semaphore::new(4))
}

fn git(root: &Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("git");
    // A repo-configured fsmonitor hook is a program the repo can name; never run it.
    cmd.arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false"])
        .arg("--no-optional-locks")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd
}

/// Keep only paths under `prefix` (the root's path inside the repo, e.g. `sub/`), made relative to it.
/// An empty key means the whole root is one untracked directory.
pub fn strip_prefix(marks: HashMap<String, GitMark>, prefix: &str) -> HashMap<String, GitMark> {
    if prefix.is_empty() {
        return marks;
    }
    let dir = prefix.trim_end_matches('/');
    marks
        .into_iter()
        .filter_map(|(k, v)| k.strip_prefix(prefix).map(|r| (r.to_string(), v)).or_else(|| (k == dir).then(|| (String::new(), v))))
        .collect()
}

async fn run(root: &Path) -> HashMap<String, GitMark> {
    let Ok(_permit) = gate().acquire().await else {
        return HashMap::new();
    };
    let prefix = match git(root).args(["rev-parse", "--show-prefix"]).output().await {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => return HashMap::new(),
    };
    let out = git(root)
        .args(["status", "--porcelain=v1", "-z", "-unormal"])
        .output()
        .await;
    match out {
        Ok(o) if o.status.success() => strip_prefix(parse_porcelain_z(&o.stdout), &prefix),
        _ => HashMap::new(),
    }
}

/// Git marks for `root`, keyed relative to `root`. Not a repo, git failing, or a 5 s timeout yields an empty map.
pub async fn status(root: &Path) -> HashMap<String, GitMark> {
    tokio::time::timeout(std::time::Duration::from_secs(5), run(root))
        .await
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_disables_fsmonitor() {
        let cmd = git(Path::new("/r"));
        let args: Vec<_> = cmd.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-C", "/r", "-c", "core.fsmonitor=false", "--no-optional-locks"]);
    }

    #[test]
    fn porcelain_z_parses_marks() {
        let m = parse_porcelain_z(b" M src/a.ts\0?? new.md\0A  b.ts\0R  new.rs\0old.rs\0UU c.ts\0?? dir/\0");
        assert_eq!(m["src/a.ts"], GitMark::Modified);
        assert_eq!(m["new.md"], GitMark::Untracked);
        assert_eq!(m["b.ts"], GitMark::Added);
        assert_eq!(m["new.rs"], GitMark::Renamed);
        assert_eq!(m["c.ts"], GitMark::Conflicted);
        assert_eq!(m["dir"], GitMark::Untracked);
        assert!(!m.contains_key("old.rs"));
    }

    #[test]
    fn serde_letters() {
        assert_eq!(serde_json::to_string(&GitMark::Conflicted).unwrap(), "\"C\"");
    }

    #[test]
    fn strips_prefix_and_skips_outside() {
        let m = parse_porcelain_z(b" M sub/a.ts\0?? other/b.ts\0?? sub/dir/\0");
        let m = strip_prefix(m, "sub/");
        assert_eq!(m.len(), 2);
        assert_eq!(m["a.ts"], GitMark::Modified);
        assert_eq!(m["dir"], GitMark::Untracked);
        let whole = strip_prefix(parse_porcelain_z(b"?? sub/\0"), "sub/");
        assert_eq!(whole[""], GitMark::Untracked);
    }

    #[tokio::test]
    async fn subdir_root_gets_relative_marks() {
        let d = tempfile::tempdir().unwrap();
        let g = |args: &[&str]| {
            assert!(std::process::Command::new("git").arg("-C").arg(d.path()).args(args).status().unwrap().success())
        };
        g(&["init", "-q"]);
        std::fs::create_dir_all(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub/a.ts"), "").unwrap();
        std::fs::write(d.path().join("sub/b.ts"), "").unwrap();
        std::fs::write(d.path().join("top.ts"), "").unwrap();
        g(&["add", "sub/a.ts"]);
        let m = status(&d.path().join("sub")).await;
        assert_eq!(m.get("a.ts"), Some(&GitMark::Added));
        assert_eq!(m.get("b.ts"), Some(&GitMark::Untracked));
        assert!(!m.contains_key("top.ts") && !m.contains_key("sub/a.ts"));
    }

    #[tokio::test]
    async fn non_repo_is_empty() {
        let d = tempfile::tempdir().unwrap();
        // tempdir may sit inside a repo on odd setups; only assert no panic + no marks for a fresh file-less dir
        let m = status(d.path()).await;
        assert!(m.is_empty());
    }
}
