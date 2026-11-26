//! Explorer watching: one non-recursive notify watch per expanded folder and per
//! open file (through its parent folder), replaced as a whole by `set`.
//!
//! Events are debounced per path and coalesced; a file is reported "removed"
//! when it no longer exists when the debounce fires, otherwise "modified".

use notify::{EventKind, RecursiveMode, Watcher as _};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(150);
/// Continuous writes still report at least this often.
const MAX_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    File { root: String, rel: String, removed: bool },
    Dir { root: String, rel: String },
}

type OnChange = Box<dyn Fn(Change) + Send + Sync>;

#[derive(Default)]
struct Shared {
    /// Root string as the frontend sent it (echoed in events) and its canonical form.
    root_label: String,
    root: PathBuf,
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
    /// Resolved git dir (worktrees keep it outside the checkout); its HEAD/index count as root changes.
    gitdir: Option<PathBuf>,
}

pub struct ExplorerWatch {
    watcher: Arc<Mutex<notify::RecommendedWatcher>>,
    /// Folders with a live notify watch.
    watched: Arc<Mutex<HashSet<PathBuf>>>,
    shared: Arc<Mutex<Shared>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ExplorerWatch {
    pub fn new(on_change: OnChange) -> Result<ExplorerWatch, String> {
        let (tx, rx) = channel();
        let watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let watcher = Arc::new(Mutex::new(watcher));
        let watched: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let (s, wd, wc) = (shared.clone(), watched.clone(), watcher.clone());
        std::thread::Builder::new()
            .name("explorer-watch".into())
            .spawn(move || debounce_loop(rx, s, wd, wc, on_change))
            .map_err(|e| e.to_string())?;
        Ok(ExplorerWatch { watcher, watched, shared })
    }

    /// Replaces every watched path. `files` and `dirs` must already be canonical and inside
    /// `root` (the caller resolves them); paths that cannot be watched are skipped.
    /// Returns the number of active OS watches.
    pub fn set(&self, root_label: &str, root: &Path, files: Vec<PathBuf>, dirs: Vec<PathBuf>) -> usize {
        let mut want: HashSet<PathBuf> = dirs.iter().cloned().collect();
        want.extend(files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)));
        let gitdir = if dirs.contains(&root.to_path_buf()) { find_gitdir(root) } else { None };
        want.extend(gitdir.clone());
        {
            let mut sh = lock(&self.shared);
            sh.root_label = root_label.to_string();
            sh.root = root.to_path_buf();
            sh.files = files.into_iter().collect();
            sh.dirs = dirs.into_iter().collect();
            sh.gitdir = gitdir;
        }
        let mut watched = lock(&self.watched);
        let mut w = lock(&self.watcher);
        // A watched folder deleted from disk lost its OS watch; forget it so it is re-added.
        for dead in watched.iter().filter(|d| !d.exists()).cloned().collect::<Vec<_>>() {
            let _ = w.unwatch(&dead);
            watched.remove(&dead);
        }
        for gone in watched.iter().filter(|d| !want.contains(*d)).cloned().collect::<Vec<_>>() {
            let _ = w.unwatch(&gone);
            watched.remove(&gone);
        }
        for d in want {
            if watched.contains(&d) {
                continue;
            }
            match w.watch(&d, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    watched.insert(d);
                }
                Err(e) => eprintln!("explorer watch {}: {e}", d.display()),
            }
        }
        watched.len()
    }

    /// Drops every watch.
    pub fn clear(&self) {
        let _ = self.set("", Path::new(""), Vec::new(), Vec::new());
    }

    pub fn root(&self) -> Option<PathBuf> {
        let r = lock(&self.shared).root.clone();
        (!r.as_os_str().is_empty()).then_some(r)
    }

    #[cfg(test)]
    fn watched_count(&self) -> usize {
        lock(&self.watched).len()
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    File(PathBuf),
    Dir(PathBuf),
}

/// `.git` of the checkout: a directory, or a file pointing at the real git dir (worktrees).
fn find_gitdir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return dot.canonicalize().ok();
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let p = Path::new(target);
    let abs = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
    abs.canonicalize().ok().filter(|d| d.is_dir())
}

fn is_head_or_index(p: &Path) -> bool {
    matches!(p.file_name().and_then(|n| n.to_str()), Some("HEAD" | "index"))
}

/// git internals churn constantly; only HEAD and index matter. Only components under `root` count.
fn ignored(root: &Path, p: &Path) -> bool {
    let rel = p.strip_prefix(root).unwrap_or(p);
    let in_git = rel.components().any(|c| c.as_os_str() == ".git");
    in_git && !matches!(p.file_name().and_then(|n| n.to_str()), Some("HEAD" | "index"))
}

fn rel_of(root: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(root).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
}

fn debounce_loop(
    rx: Receiver<notify::Result<notify::Event>>,
    shared: Arc<Mutex<Shared>>,
    watched: Arc<Mutex<HashSet<PathBuf>>>,
    watcher: Arc<Mutex<notify::RecommendedWatcher>>,
    on_change: OnChange,
) {
    // key -> (first seen, deadline)
    let mut due: HashMap<Key, (Instant, Instant)> = HashMap::new();
    loop {
        let msg = match due.values().map(|v| v.1).min() {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            },
        };
        for res in msg.into_iter().chain(rx.try_iter()) {
            let Ok(ev) = res else { continue };
            if matches!(ev.kind, EventKind::Access(_)) {
                continue;
            }
            if matches!(ev.kind, EventKind::Remove(_)) {
                let mut wd = lock(&watched);
                for p in ev.paths.iter() {
                    if wd.remove(p) {
                        let _ = lock(&watcher).unwatch(p);
                    }
                }
                for p in wd.iter().filter(|p| !p.exists()).cloned().collect::<Vec<_>>() {
                    wd.remove(&p);
                }
            }
            let sh = lock(&shared);
            let bump = |due: &mut HashMap<Key, (Instant, Instant)>, key: Key| {
                let now = Instant::now();
                let e = due.entry(key).or_insert((now, now));
                e.1 = (now + DEBOUNCE).min(e.0 + MAX_WAIT);
            };
            for p in &ev.paths {
                if sh.gitdir.as_deref().is_some_and(|g| p.parent() == Some(g)) {
                    if is_head_or_index(p) && sh.dirs.contains(&sh.root) {
                        bump(&mut due, Key::Dir(sh.root.clone()));
                    }
                    continue;
                }
                if ignored(&sh.root, p) {
                    continue;
                }
                if sh.files.contains(p) {
                    bump(&mut due, Key::File(p.clone()));
                }
                if let Some(parent) = p.parent().filter(|d| sh.dirs.contains(*d)) {
                    bump(&mut due, Key::Dir(parent.to_path_buf()));
                }
            }
        }
        let now = Instant::now();
        let fire: Vec<Key> = due.iter().filter(|(_, v)| v.1 <= now).map(|(k, _)| k.clone()).collect();
        for key in fire {
            due.remove(&key);
            let (label, root, still) = {
                let sh = lock(&shared);
                let still = match &key {
                    Key::File(p) => sh.files.contains(p),
                    Key::Dir(p) => sh.dirs.contains(p),
                };
                (sh.root_label.clone(), sh.root.clone(), still)
            };
            if !still {
                continue;
            }
            let change = match &key {
                Key::File(p) => rel_of(&root, p).map(|rel| Change::File { root: label, rel, removed: !p.exists() }),
                Key::Dir(p) => rel_of(&root, p).map(|rel| Change::Dir { root: label, rel }),
            };
            if let Some(c) = change {
                on_change(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn harness() -> (ExplorerWatch, mpsc::Receiver<Change>) {
        let (tx, rx) = mpsc::channel();
        let w = ExplorerWatch::new(Box::new(move |c| {
            let _ = tx.send(c);
        }))
        .unwrap();
        (w, rx)
    }

    fn until(rx: &mpsc::Receiver<Change>, ms: u64, f: impl Fn(&Change) -> bool) -> Option<Change> {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(c) if f(&c) => return Some(c),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Everything delivered before the sentinel change arrives (events are ordered).
    fn drain_until_sentinel(rx: &mpsc::Receiver<Change>, sentinel: &Path, rel: &str) -> Vec<Change> {
        let mut got = Vec::new();
        let end = Instant::now() + Duration::from_secs(5);
        let mut n = 0;
        while Instant::now() < end {
            std::fs::write(sentinel, format!("{n}")).unwrap();
            n += 1;
            while let Ok(c) = rx.recv_timeout(Duration::from_millis(400)) {
                if matches!(&c, Change::File { rel: r, .. } if r == rel) {
                    return got;
                }
                got.push(c);
            }
        }
        panic!("sentinel never arrived");
    }

    fn canon(d: &tempfile::TempDir) -> PathBuf {
        d.path().canonicalize().unwrap()
    }

    #[test]
    fn file_change_debounced_and_removed_reported() {
        let d = tempfile::tempdir().unwrap();
        let root = canon(&d);
        let (a, s) = (root.join("a.md"), root.join("sentinel"));
        std::fs::write(&a, "0").unwrap();
        std::fs::write(&s, "0").unwrap();
        let (w, rx) = harness();
        w.set("R", &root, vec![a.clone()], vec![]);
        for i in 0..10 {
            std::fs::write(&a, format!("{i}")).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let first = until(&rx, 3000, |c| matches!(c, Change::File { .. })).expect("modified event");
        assert_eq!(first, Change::File { root: "R".into(), rel: "a.md".into(), removed: false });
        std::fs::remove_file(&a).unwrap();
        let gone = until(&rx, 3000, |c| matches!(c, Change::File { removed: true, .. }));
        assert!(gone.is_some(), "removed event");
        // burst produced exactly one modified: nothing else queued
        assert!(rx.try_iter().all(|c| !matches!(c, Change::File { removed: false, .. })));
        let _ = s;
    }

    #[test]
    fn set_replaces_previous_paths() {
        let d = tempfile::tempdir().unwrap();
        let root = canon(&d);
        let (a, b) = (root.join("sub/a"), root.join("other/b"));
        std::fs::create_dir_all(a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "1").unwrap();
        let (w, rx) = harness();
        w.set("R", &root, vec![a.clone()], vec![]);
        assert_eq!(w.set("R", &root, vec![b.clone()], vec![]), 1);
        std::fs::write(&a, "2").unwrap();
        let seen = drain_until_sentinel(&rx, &b, "other/b");
        assert!(seen.is_empty(), "old path silent: {seen:?}");
    }

    #[test]
    fn dir_events_are_non_recursive_and_skip_git_internals() {
        let d = tempfile::tempdir().unwrap();
        let root = canon(&d);
        std::fs::create_dir_all(root.join("deep/er")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("s"), "").unwrap();
        let (w, rx) = harness();
        w.set("R", &root, vec![root.join("s")], vec![root.clone()]);
        std::fs::write(root.join("deep/er/x"), "1").unwrap();
        std::fs::write(root.join(".git/objects"), "1").unwrap();
        let seen = drain_until_sentinel(&rx, &root.join("s"), "s");
        assert!(seen.iter().all(|c| matches!(c, Change::Dir { rel, .. } if rel.is_empty())), "{seen:?}");
        // the dir events above come only from the sentinel writes themselves
        w.clear();
        assert_eq!(w.watched_count(), 0);
        assert!(w.root().is_none());
    }

    #[test]
    fn deleted_and_recreated_dir_is_rewatched() {
        let d = tempfile::tempdir().unwrap();
        let root = canon(&d);
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let (w, rx) = harness();
        assert_eq!(w.set("R", &root, vec![], vec![sub.clone()]), 1);
        std::fs::remove_dir_all(&sub).unwrap();
        let end = Instant::now() + Duration::from_secs(3);
        while lock(&w.watched).contains(&sub) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!lock(&w.watched).contains(&sub), "stale watch dropped");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(w.set("R", &root, vec![], vec![sub.clone()]), 1);
        std::fs::write(sub.join("n"), "1").unwrap();
        let c = until(&rx, 3000, |c| matches!(c, Change::Dir { .. })).expect("event after recreate");
        assert_eq!(c, Change::Dir { root: "R".into(), rel: "sub".into() });
    }

    #[test]
    fn continuous_writes_still_report_within_max_wait() {
        let d = tempfile::tempdir().unwrap();
        let root = canon(&d);
        let a = root.join("a");
        std::fs::write(&a, "0").unwrap();
        let (w, rx) = harness();
        w.set("R", &root, vec![a.clone()], vec![]);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (st, ap) = (stop.clone(), a.clone());
        let writer = std::thread::spawn(move || {
            let mut i = 0;
            while !st.load(std::sync::atomic::Ordering::SeqCst) {
                std::fs::write(&ap, format!("{i}")).unwrap();
                i += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let got = until(&rx, 2500, |c| matches!(c, Change::File { .. }));
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        writer.join().unwrap();
        assert!(got.is_some(), "reported during continuous writes");
    }

    #[test]
    fn worktree_gitdir_head_change_reports_root_dir() {
        let d = tempfile::tempdir().unwrap();
        let base = canon(&d);
        let (root, gd) = (base.join("wt"), base.join("repo/.git/worktrees/wt"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&gd).unwrap();
        std::fs::write(gd.join("HEAD"), "ref: refs/heads/a\n").unwrap();
        std::fs::write(root.join(".git"), format!("gitdir: {}\n", gd.display())).unwrap();
        let (w, rx) = harness();
        assert_eq!(w.set("R", &root, vec![], vec![root.clone()]), 2);
        std::fs::write(gd.join("HEAD"), "ref: refs/heads/b\n").unwrap();
        let c = until(&rx, 3000, |_| true).expect("root dir-changed");
        assert_eq!(c, Change::Dir { root: "R".into(), rel: "".into() });
    }

    #[test]
    fn ignored_only_counts_git_below_root() {
        let root = Path::new("/x/.git/wt");
        assert!(!ignored(root, Path::new("/x/.git/wt/a")));
        assert!(ignored(root, Path::new("/x/.git/wt/.git/objects")));
        assert!(!ignored(root, Path::new("/x/.git/wt/.git/HEAD")));
    }
}
