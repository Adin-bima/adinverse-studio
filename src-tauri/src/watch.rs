//! File watching with a per-path debounce.
//!
//! A watched file is observed through its parent directory, so editors and git
//! replacing it by rename (`HEAD.lock` -> `HEAD`) are still seen.

use notify::{EventKind, RecursiveMode, Watcher as _};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(150);

type OnChange = Box<dyn Fn(PathBuf) + Send + Sync>;

struct Inner {
    watcher: notify::RecommendedWatcher,
    /// Watched directory to the number of targets using it.
    dirs: HashMap<PathBuf, usize>,
    /// Target to the directory watched for it.
    targets: HashMap<PathBuf, PathBuf>,
}

pub struct Watcher {
    inner: Mutex<Inner>,
    /// Shared with the debounce thread; the notify callback never locks anything.
    targets: Arc<Mutex<HashSet<PathBuf>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Watcher {
    pub fn new(on_change: OnChange) -> Result<Watcher, String> {
        let (tx, rx) = channel();
        let watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
        let targets: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let t = targets.clone();
        std::thread::Builder::new()
            .name("watch-debounce".into())
            .spawn(move || debounce_loop(rx, t, on_change))
            .map_err(|e| e.to_string())?;
        Ok(Watcher {
            inner: Mutex::new(Inner { watcher, dirs: HashMap::new(), targets: HashMap::new() }),
            targets,
        })
    }

    /// Watches a file (through its directory) or a directory (its direct entries).
    pub fn watch(&self, path: &Path) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        if inner.targets.contains_key(path) {
            return Ok(());
        }
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().ok_or("path has no parent")?.to_path_buf()
        };
        if !inner.dirs.contains_key(&dir) {
            inner.watcher.watch(&dir, RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
        }
        *inner.dirs.entry(dir.clone()).or_default() += 1;
        inner.targets.insert(path.to_path_buf(), dir);
        lock(&self.targets).insert(path.to_path_buf());
        Ok(())
    }

    pub fn unwatch(&self, path: &Path) {
        let mut inner = lock(&self.inner);
        let Some(dir) = inner.targets.remove(path) else { return };
        lock(&self.targets).remove(path);
        let left = inner.dirs.get_mut(&dir).map(|n| {
            *n -= 1;
            *n
        });
        if left == Some(0) {
            inner.dirs.remove(&dir);
            let _ = inner.watcher.unwatch(&dir);
        }
    }

    /// Replaces the whole set of watched paths; paths that cannot be watched are skipped.
    pub fn set(&self, paths: &[PathBuf]) {
        let want: HashSet<&PathBuf> = paths.iter().collect();
        let current: Vec<PathBuf> = lock(&self.inner).targets.keys().cloned().collect();
        for p in current.iter().filter(|p| !want.contains(p)) {
            self.unwatch(p);
        }
        for p in paths {
            if let Err(e) = self.watch(p) {
                eprintln!("watch {}: {e}", p.display());
            }
        }
    }
}

fn debounce_loop(
    rx: Receiver<notify::Result<notify::Event>>,
    targets: Arc<Mutex<HashSet<PathBuf>>>,
    on_change: OnChange,
) {
    let mut due: HashMap<PathBuf, Instant> = HashMap::new();
    loop {
        let next = due.values().min().copied();
        let msg = match next {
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
        // Take everything already queued first, so a late wake-up does not split a burst.
        for res in msg.into_iter().chain(rx.try_iter()) {
            let Ok(ev) = res else { continue };
            // Reads (git reading HEAD) must not count as changes.
            if matches!(ev.kind, EventKind::Access(_)) {
                continue;
            }
            let t = lock(&targets);
            for p in &ev.paths {
                let hit = if t.contains(p) {
                    Some(p.clone())
                } else {
                    p.parent().filter(|d| t.contains(*d)).map(Path::to_path_buf)
                };
                if let Some(hit) = hit {
                    due.insert(hit, Instant::now() + DEBOUNCE);
                }
            }
        }
        let now = Instant::now();
        let fire: Vec<PathBuf> = due.iter().filter(|(_, at)| **at <= now).map(|(p, _)| p.clone()).collect();
        for p in fire {
            due.remove(&p);
            if lock(&targets).contains(&p) {
                on_change(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn counting() -> (Watcher, Arc<AtomicUsize>, Arc<std::sync::Mutex<Vec<PathBuf>>>) {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (n2, s2) = (n.clone(), seen.clone());
        let w = Watcher::new(Box::new(move |p| {
            n2.fetch_add(1, Ordering::SeqCst);
            s2.lock().unwrap().push(p);
        }))
        .unwrap();
        (w, n, seen)
    }

    #[test]
    fn watcher_reports_change_once_per_burst() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("HEAD");
        std::fs::write(&f, "ref: refs/heads/main\n").unwrap();
        let (w, n, seen) = counting();
        w.watch(&f).unwrap();
        for i in 0..5 {
            std::fs::write(&f, format!("ref: refs/heads/b{i}\n")).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(n.load(Ordering::SeqCst), 1);
        assert_eq!(seen.lock().unwrap()[0], f);
    }

    #[test]
    fn atomic_rename_is_seen_and_unwatch_stops() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("HEAD");
        let other = d.path().join("other");
        std::fs::write(&f, "x").unwrap();
        let (w, n, _) = counting();
        w.watch(&f).unwrap();
        // git writes HEAD.lock and renames it over HEAD.
        let lock = d.path().join("HEAD.lock");
        std::fs::write(&lock, "y").unwrap();
        std::fs::rename(&lock, &f).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(n.load(Ordering::SeqCst), 1);
        std::fs::write(&other, "z").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(n.load(Ordering::SeqCst), 1, "sibling files are not reported");
        w.unwatch(&f);
        std::fs::write(&f, "w").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn set_replaces_watched_paths() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "1").unwrap();
        let (w, n, seen) = counting();
        w.set(&[a.clone()]);
        w.set(&[b.clone()]);
        std::fs::write(&a, "2").unwrap();
        std::fs::write(&b, "2").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(n.load(Ordering::SeqCst), 1);
        assert_eq!(seen.lock().unwrap()[0], b);
    }
}
