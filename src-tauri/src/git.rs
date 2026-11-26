//! Branch and dirty state of a checkout, via the `git` binary.

use crate::watch::Watcher;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::process::Command;
use tokio::sync::Semaphore;

/// Most `git` processes running at once (many spaces refresh together).
const MAX_GIT: usize = 4;
static GIT_SLOTS: OnceLock<Semaphore> = OnceLock::new();

/// Set once `git` is missing or unusable; every later lookup is skipped for the
/// rest of the session (no process per space, no repeated install prompt).
static GIT_OFF: AtomicBool = AtomicBool::new(false);
const GIT_OFF_TEXT: &str = "git tidak tersedia";

/// True when a failed `git` run means git itself is unusable: the binary cannot be
/// started, or the macOS stub asks for the Command Line Tools.
fn git_unusable(spawn: Option<std::io::ErrorKind>, stderr: &str) -> bool {
    use std::io::ErrorKind;
    if let Some(kind) = spawn {
        return matches!(kind, ErrorKind::NotFound | ErrorKind::PermissionDenied);
    }
    stderr.contains("xcrun: error") || stderr.contains("xcode-select")
}

async fn git(checkout: &Path, args: &[&str]) -> Result<String, String> {
    if GIT_OFF.load(Ordering::Relaxed) {
        return Err(GIT_OFF_TEXT.into());
    }
    let _slot = GIT_SLOTS
        .get_or_init(|| Semaphore::new(MAX_GIT))
        .acquire()
        .await
        .map_err(|e| e.to_string())?;
    if GIT_OFF.load(Ordering::Relaxed) {
        return Err(GIT_OFF_TEXT.into());
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(checkout).args(args).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match cmd.output().await {
        Ok(out) => out,
        Err(e) => {
            if git_unusable(Some(e.kind()), "") {
                GIT_OFF.store(true, Ordering::Relaxed);
                return Err(GIT_OFF_TEXT.into());
            }
            return Err(e.to_string());
        }
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if git_unusable(None, &stderr) {
            GIT_OFF.store(true, Ordering::Relaxed);
            return Err(GIT_OFF_TEXT.into());
        }
        return Err(stderr);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `None` when detached or not a repository.
pub async fn current_branch(checkout: &Path) -> Option<String> {
    let out = git(checkout, &["branch", "--show-current"]).await.ok()?;
    Some(out.trim().to_string()).filter(|b| !b.is_empty())
}

/// True when `git status` lists any change, untracked files included.
/// `--no-optional-locks` keeps it from taking `index.lock` while agents run git.
pub async fn is_dirty(checkout: &Path) -> Result<bool, String> {
    let out = git(checkout, &["--no-optional-locks", "status", "--porcelain", "-unormal"]).await?;
    Ok(!out.trim().is_empty())
}

/// The HEAD file of a checkout: `.git/HEAD`, or `<gitdir>/HEAD` for a linked worktree.
pub fn head_file(checkout: &Path) -> Option<PathBuf> {
    let dot = checkout.join(".git");
    let meta = std::fs::metadata(&dot).ok()?;
    if meta.is_dir() {
        return Some(dot.join("HEAD"));
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let gitdir = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    if gitdir.is_empty() {
        return None;
    }
    Some(checkout.join(gitdir).join("HEAD"))
}

/// Watches the HEAD file of each checkout and reports `(checkout, branch)` on change.
pub struct HeadWatch {
    watcher: Watcher,
    /// HEAD file to the checkout paths it belongs to.
    heads: Arc<Mutex<HashMap<PathBuf, Vec<String>>>>,
}

pub type BranchSink = Arc<dyn Fn(String, Option<String>) + Send + Sync>;

impl HeadWatch {
    pub fn new(sink: BranchSink) -> Result<HeadWatch, String> {
        let heads: Arc<Mutex<HashMap<PathBuf, Vec<String>>>> = Arc::default();
        let h = heads.clone();
        let watcher = Watcher::new(Box::new(move |head: PathBuf| {
            let checkouts = h.lock().unwrap_or_else(|e| e.into_inner()).get(&head).cloned();
            for checkout in checkouts.unwrap_or_default() {
                let sink = sink.clone();
                tauri::async_runtime::spawn(async move {
                    let branch = current_branch(Path::new(&checkout)).await;
                    sink(checkout, branch);
                });
            }
        }))?;
        Ok(HeadWatch { watcher, heads })
    }

    /// Replaces the watched checkouts; paths without a HEAD file are skipped.
    pub fn set(&self, checkouts: &[String]) {
        let mut map: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for c in checkouts {
            // Watcher events carry real paths (macOS FSEvents resolves symlinks).
            if let Some(head) = head_file(Path::new(c)).map(|h| std::fs::canonicalize(&h).unwrap_or(h)) {
                map.entry(head).or_default().push(c.clone());
            }
        }
        let files: Vec<PathBuf> = map.keys().cloned().collect();
        *self.heads.lock().unwrap_or_else(|e| e.into_inner()) = map;
        self.watcher.set(&files);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn head_file_for_main_and_linked_worktree() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("main/.git")).unwrap();
        std::fs::create_dir_all(d.path().join("wt")).unwrap();
        std::fs::write(
            d.path().join("wt/.git"),
            format!("gitdir: {}\n", d.path().join("main/.git/worktrees/wt").display()),
        )
        .unwrap();
        assert_eq!(head_file(&d.path().join("main")), Some(d.path().join("main/.git/HEAD")));
        assert_eq!(head_file(&d.path().join("wt")), Some(d.path().join("main/.git/worktrees/wt/HEAD")));
        assert_eq!(head_file(&d.path().join("nope")), None);
    }

    #[test]
    fn unusable_git_is_detected() {
        use std::io::ErrorKind;
        assert!(git_unusable(Some(ErrorKind::NotFound), ""));
        assert!(git_unusable(Some(ErrorKind::PermissionDenied), ""));
        assert!(!git_unusable(Some(ErrorKind::Interrupted), ""), "transient errors keep git on");
        assert!(git_unusable(None, "xcrun: error: invalid active developer path (/Library/Developer/CommandLineTools)"));
        assert!(git_unusable(None, "No developer tools were found, requesting install. Run xcode-select --install"));
        assert!(!git_unusable(None, "fatal: not a git repository (or any of the parent directories): .git"));
    }

    #[test]
    fn head_file_relative_gitdir() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("wt")).unwrap();
        std::fs::write(d.path().join("wt/.git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();
        assert_eq!(head_file(&d.path().join("wt")), Some(d.path().join("wt/../main/.git/worktrees/wt/HEAD")));
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[tokio::test]
    async fn branch_and_dirty_on_temp_repo() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        git(p, &["init", "-q", "-b", "main"]);
        std::fs::write(p.join("a"), "1").unwrap();
        git(p, &["add", "a"]);
        git(p, &["commit", "-q", "-m", "init"]);
        assert_eq!(current_branch(p).await.as_deref(), Some("main"));
        assert_eq!(is_dirty(p).await, Ok(false));
        std::fs::write(p.join("b"), "new").unwrap();
        assert_eq!(is_dirty(p).await, Ok(true));
        git(p, &["checkout", "-q", "--detach"]);
        assert_eq!(current_branch(p).await, None);
        assert!(is_dirty(&p.join("missing")).await.is_err());
        assert!(!p.join(".git/index.lock").exists());
        assert_eq!(current_branch(&p.join("missing")).await, None);
    }

    #[tokio::test]
    async fn git_runs_at_most_four_at_once() {
        let d = tempfile::tempdir().unwrap();
        git(d.path(), &["init", "-q", "-b", "main"]);
        let dir = d.path().to_path_buf();
        let runs = (0..12).map(|_| {
            let dir = dir.clone();
            async move { current_branch(&dir).await }
        });
        let out = futures_join_all(runs).await;
        assert!(out.iter().all(|b| b.as_deref() == Some("main")));
        // Other tests share the global slots, so only the upper bound is stable.
        assert!(GIT_SLOTS.get().is_some_and(|s| s.available_permits() <= MAX_GIT));
    }

    async fn futures_join_all<F: std::future::Future>(fs: impl Iterator<Item = F>) -> Vec<F::Output>
    where
        F: Send + 'static,
        F::Output: Send + 'static,
    {
        let hs: Vec<_> = fs.map(tokio::spawn).collect();
        let mut out = Vec::new();
        for h in hs {
            out.push(h.await.unwrap());
        }
        out
    }
}
