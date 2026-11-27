//! One-time copy of the legacy "Herdr Shell" data folder into the new one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

pub const MARKER: &str = "migrated-from-herdr-shell.json";

const TEMP_INFIX: &str = ".migrating-";
// A peer process still copying keeps its temp dir fresh; only older ones are stale.
const STALE_AFTER: Duration = Duration::from_secs(10 * 60);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

// Serializes in-process callers; they share one temp dir name (same pid).
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    AlreadyDone,
    Fresh,
    Copied { files: usize },
    /// The new app is running on a marker-less data dir: merging now would overwrite its
    /// live files. Nothing was changed; the next start retries.
    Deferred,
}

pub fn legacy_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(crate::control::LEGACY_IDENTIFIER))
}

fn read_marker(new: &Path) -> Option<serde_json::Value> {
    let raw = fs::read_to_string(new.join(MARKER)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn mcp_done(new: &Path) -> bool {
    read_marker(new)
        .and_then(|v| v.get("mcp").and_then(|m| m.as_bool()))
        .unwrap_or(false)
}

fn write_marker(dir: &Path, mcp: bool) -> io::Result<()> {
    let body = serde_json::json!({
        "data": true,
        "mcp": mcp,
        "at": chrono::Local::now().to_rfc3339(),
    });
    // Unique per process and per call so concurrent writers never share a tmp file.
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{MARKER}.tmp-{}-{seq}", std::process::id()));
    fs::write(&tmp, serde_json::to_vec_pretty(&body).map_err(io::Error::other)?)?;
    let target = dir.join(MARKER);
    match fs::rename(&tmp, &target) {
        Ok(()) => Ok(()),
        // A peer won the race and already published a marker.
        Err(_) if target.exists() => {
            let _ = fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// The MCP move is due only after the data migration finished (marker present).
pub fn mcp_pending(new: &Path) -> bool {
    new.join(MARKER).exists() && !mcp_done(new)
}

/// Flips `mcp` on an existing marker. Without one it refuses: writing a marker here would
/// mark an unfinished data migration as done.
pub fn mark_mcp_done(new: &Path) -> io::Result<()> {
    if !new.join(MARKER).exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "migrasi data belum selesai"));
    }
    write_marker(new, true)
}

fn skipped(name: &str) -> bool {
    name.ends_with(".lock") || name == "control.sock"
}

/// Copies `src` into `dst`, skipping locks, the control socket and symlinks.
/// Existing files in `dst` are overwritten: legacy data wins. Returns the number of files written.
fn copy_tree(src: &Path, dst: &Path) -> io::Result<usize> {
    // Private like the data dir itself: the temp root is renamed into place as-is.
    crate::control::ensure_private_dir(dst)?;
    let mut count = 0;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        // The marker is never copied: it is written last, once the data is complete.
        if skipped(&name.to_string_lossy()) || name == MARKER {
            continue;
        }
        let ft = entry.file_type()?;
        let target = dst.join(&name);
        if ft.is_symlink() {
            continue;
        } else if ft.is_dir() {
            count += copy_tree(&entry.path(), &target)?;
        } else if ft.is_file() {
            fs::copy(entry.path(), &target)?;
            count += 1;
        }
    }
    Ok(count)
}

fn is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age > STALE_AFTER)
}

fn clean_leftovers(new: &Path, own: &Path) {
    let (Some(parent), Some(base)) = (new.parent(), new.file_name()) else {
        return;
    };
    let prefix = format!("{}{TEMP_INFIX}", base.to_string_lossy());
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path != own && e.file_name().to_string_lossy().starts_with(&prefix) && is_stale(&path) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn temp_path(new: &Path) -> PathBuf {
    let mut name = new.file_name().unwrap_or_default().to_os_string();
    name.push(format!("{TEMP_INFIX}{}", std::process::id()));
    new.with_file_name(name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    Ready(Outcome),
    LegacyRunning,
}

/// Migrates unless the legacy app is still running (its files may be mid-write).
/// Once the marker exists the legacy app is irrelevant.
pub fn prepare(
    old: &Path,
    new: &Path,
    legacy_alive: impl Fn() -> bool,
    new_alive: impl Fn() -> bool,
) -> io::Result<Startup> {
    if !new.join(MARKER).exists() && legacy_alive() {
        return Ok(Startup::LegacyRunning);
    }
    migrate_dir_guarded(old, new, new_alive).map(Startup::Ready)
}

/// True when a legacy "Herdr Shell" GUI answers a ping on its control socket.
pub fn legacy_alive() -> bool {
    crate::control::legacy_control_name(&crate::control::current_user()).is_some_and(answers_ping)
}

/// True when an Adinverse Studio GUI answers a ping on its control socket.
pub fn new_app_alive() -> bool {
    crate::control::cli_data_dir()
        .map(|d| crate::control::control_name(&d, &crate::control::current_user()))
        .is_some_and(answers_ping)
}

fn answers_ping(name: String) -> bool {
    use crate::control::{client, proto::Request};
    let ping = async move {
        let Some(mut conn) = client::connect(&name).await else {
            return false;
        };
        client::request_timeout(&mut conn, &Request::Ping, Duration::from_millis(500)).await.is_ok()
    };
    // Own thread: callers may already sit inside a tokio runtime, where block_on panics.
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|rt| rt.block_on(ping))
            .unwrap_or(false)
    })
    .join()
    .unwrap_or(false)
}

/// `prepare` with the real data dirs. `None` when the data dir cannot be resolved.
pub fn prepare_default() -> Option<io::Result<Startup>> {
    prepare_default_with(legacy_alive)
}

pub fn prepare_default_with(alive: impl Fn() -> bool) -> Option<io::Result<Startup>> {
    let new = crate::control::cli_data_dir()?;
    // No legacy dir resolvable: point at a sibling that never exists, which yields Fresh.
    let old = legacy_data_dir().unwrap_or_else(|| new.with_extension("legacy-none"));
    Some(prepare(&old, &new, alive, new_app_alive))
}

pub fn migrate_dir(old: &Path, new: &Path) -> io::Result<Outcome> {
    migrate_dir_guarded(old, new, || false)
}

/// `new_alive` is asked only before merging into an existing marker-less `new`.
pub fn migrate_dir_guarded(old: &Path, new: &Path, new_alive: impl Fn() -> bool) -> io::Result<Outcome> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if new.join(MARKER).exists() {
        return Ok(Outcome::AlreadyDone);
    }
    if !old.exists() {
        crate::control::ensure_private_dir(new)?;
        write_marker(new, true)?;
        return Ok(Outcome::Fresh);
    }

    let tmp = temp_path(new);
    // Same pid under the mutex: anything here is left over from a crashed run.
    let _ = fs::remove_dir_all(&tmp);
    clean_leftovers(new, &tmp);
    let files = match copy_tree(old, &tmp).and_then(|n| write_marker(&tmp, false).map(|_| n)) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };

    if let Err(e) = fs::rename(&tmp, new) {
        if !new.exists() {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        if new_alive() {
            let _ = fs::remove_dir_all(&tmp);
            return Ok(Outcome::Deferred);
        }
        let merged = merge_into(&tmp, new);
        let _ = fs::remove_dir_all(&tmp);
        if !merged? {
            return Ok(Outcome::AlreadyDone);
        }
    }
    Ok(Outcome::Copied { files })
}

/// `new` already exists without a marker: legacy files overwrite, then the marker goes last.
/// Returns false (copying nothing) when a peer already finished.
fn merge_into(tmp: &Path, new: &Path) -> io::Result<bool> {
    if new.join(MARKER).exists() {
        return Ok(false);
    }
    copy_tree(tmp, new)?;
    if !new.join(MARKER).exists() {
        write_marker(new, false)?;
    }
    Ok(true)
}

/// Blocks until the migration can run, nagging with `notify` (first poll, then every
/// 60 polls) while the legacy app is running.
pub fn wait_for_legacy(
    mut prepare: impl FnMut() -> io::Result<Startup>,
    mut notify: impl FnMut(),
    mut sleep: impl FnMut(Duration),
) -> io::Result<Outcome> {
    let mut polls: u32 = 0;
    loop {
        match prepare()? {
            Startup::Ready(o) => return Ok(o),
            Startup::LegacyRunning => {
                if polls % 60 == 0 {
                    notify();
                }
                polls += 1;
                sleep(Duration::from_secs(1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, body: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }

    #[test]
    fn prepare_waits_for_legacy() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        assert_eq!(prepare(&old, &new, || true, || false).unwrap(), Startup::LegacyRunning);
        assert!(!new.exists());
    }

    #[test]
    fn prepare_ignores_legacy_after_done() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        migrate_dir(&old, &new).unwrap();
        assert_eq!(prepare(&old, &new, || true, || false).unwrap(), Startup::Ready(Outcome::AlreadyDone));
    }

    #[test]
    fn fresh_when_old_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let new = tmp.path().join("new");
        assert_eq!(migrate_dir(&tmp.path().join("old"), &new).unwrap(), Outcome::Fresh);
        assert!(new.join(MARKER).exists());
        assert!(mcp_done(&new));
    }

    #[test]
    fn copies_and_skips_locks() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        write(&old.join("queue.json"), "q");
        write(&old.join("heavy.slot1.lock"), "");
        write(&old.join("control.sock"), "");
        write(&old.join("localstorage/a.db"), "db");
        assert_eq!(migrate_dir(&old, &new).unwrap(), Outcome::Copied { files: 3 });
        assert_eq!(fs::read_to_string(new.join("state.json")).unwrap(), "s");
        assert!(!new.join("heavy.slot1.lock").exists());
        assert!(!new.join("control.sock").exists());
        assert!(new.join("localstorage/a.db").exists());
        assert!(!mcp_done(&new));
        assert!(old.join("state.json").exists());
    }

    #[test]
    fn second_run_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        migrate_dir(&old, &new).unwrap();
        assert_eq!(migrate_dir(&old, &new).unwrap(), Outcome::AlreadyDone);
        let tmp2 = tempfile::tempdir().unwrap();
        let new2 = tmp2.path().join("new");
        migrate_dir(&tmp2.path().join("old"), &new2).unwrap();
        assert_eq!(migrate_dir(&tmp2.path().join("old"), &new2).unwrap(), Outcome::AlreadyDone);
    }

    #[test]
    fn existing_new_without_marker_takes_legacy() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("localstorage/a.db"), "lama");
        write(&old.join("state.json"), "s");
        write(&new.join("localstorage/a.db"), "baru");
        migrate_dir(&old, &new).unwrap();
        assert_eq!(fs::read_to_string(new.join("localstorage/a.db")).unwrap(), "lama");
        assert!(new.join("state.json").exists());
        assert!(new.join(MARKER).exists());
        assert!(!mcp_done(&new));
    }

    #[test]
    fn merge_stops_if_peer_marked() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, new) = (tmp.path().join("src"), tmp.path().join("new"));
        write(&src.join("a.db"), "lama");
        write(&new.join("a.db"), "baru");
        write_marker(&new, true).unwrap();
        assert!(!merge_into(&src, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("a.db")).unwrap(), "baru");
        assert_eq!(migrate_dir(&src, &new).unwrap(), Outcome::AlreadyDone);
    }

    #[test]
    fn wait_notifies_then_proceeds() {
        let mut calls = 0;
        let mut notes = 0;
        let out = wait_for_legacy(
            || {
                calls += 1;
                Ok(if calls <= 2 { Startup::LegacyRunning } else { Startup::Ready(Outcome::Fresh) })
            },
            || notes += 1,
            |_| {},
        )
        .unwrap();
        assert_eq!((out, notes), (Outcome::Fresh, 1));

        let mut calls = 0;
        let mut notes = 0;
        wait_for_legacy(
            || {
                calls += 1;
                Ok(if calls <= 61 { Startup::LegacyRunning } else { Startup::Ready(Outcome::Fresh) })
            },
            || notes += 1,
            |_| {},
        )
        .unwrap();
        assert_eq!(notes, 2);
    }

    #[test]
    fn leftover_temp_is_cleaned() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        let stale = tmp.path().join("new.migrating-999");
        write(&stale.join("x"), "x");
        // Age the dir itself: staleness is judged by the directory's mtime.
        let aged = SystemTime::now() - Duration::from_secs(11 * 60);
        fs::File::open(&stale)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(aged))
            .unwrap();
        migrate_dir(&old, &new).unwrap();
        assert!(!stale.exists());
    }

    #[test]
    fn fresh_peer_temp_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        write(&tmp.path().join("new.migrating-424242/x"), "x");
        assert_eq!(migrate_dir(&old, &new).unwrap(), Outcome::Copied { files: 1 });
        assert!(tmp.path().join("new.migrating-424242/x").exists());
        assert!(new.join("state.json").exists());
    }

    #[test]
    fn mark_mcp_done_flips_flag() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        migrate_dir(&old, &new).unwrap();
        mark_mcp_done(&new).unwrap();
        assert!(mcp_done(&new));
    }

    #[test]
    fn mcp_mark_without_data_marker_keeps_data_migration_open() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        // A failed data migration left `new` without a marker.
        write(&new.join("inbox.json"), "x");
        assert!(!mcp_pending(&new));
        assert!(mark_mcp_done(&new).is_err());
        assert!(!new.join(MARKER).exists());
        assert_eq!(migrate_dir(&old, &new).unwrap(), Outcome::Copied { files: 1 });
        assert!(mcp_pending(&new));
        mark_mcp_done(&new).unwrap();
        assert!(!mcp_pending(&new));
    }

    #[cfg(unix)]
    #[test]
    fn migrated_dir_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        write(&old.join("localstorage/a.db"), "db");
        assert_eq!(migrate_dir(&old, &new).unwrap(), Outcome::Copied { files: 2 });
        for d in [new.clone(), new.join("localstorage")] {
            assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700, "{d:?}");
        }
    }

    #[test]
    fn merge_deferred_while_new_app_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("a.db"), "lama");
        write(&new.join("a.db"), "baru");
        assert_eq!(migrate_dir_guarded(&old, &new, || true).unwrap(), Outcome::Deferred);
        assert_eq!(fs::read_to_string(new.join("a.db")).unwrap(), "baru");
        assert!(!new.join(MARKER).exists());
        let leftovers = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".migrating-"))
            .count();
        assert_eq!(leftovers, 0);
        // Once the new app is gone the merge runs and legacy wins.
        assert_eq!(migrate_dir_guarded(&old, &new, || false).unwrap(), Outcome::Copied { files: 1 });
        assert_eq!(fs::read_to_string(new.join("a.db")).unwrap(), "lama");
    }

    #[test]
    fn new_app_check_only_guards_merge() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("a.db"), "lama");
        // Rename path: `new` missing, so the alive check is irrelevant.
        assert_eq!(migrate_dir_guarded(&old, &new, || true).unwrap(), Outcome::Copied { files: 1 });
        let new2 = tmp.path().join("new2");
        // Fresh path.
        assert_eq!(migrate_dir_guarded(&tmp.path().join("none"), &new2, || true).unwrap(), Outcome::Fresh);
        assert_eq!(
            prepare(&old, &tmp.path().join("new3"), || false, || true).unwrap(),
            Startup::Ready(Outcome::Copied { files: 1 })
        );
    }

    #[test]
    fn concurrent_runs_one_result() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        write(&old.join("state.json"), "s");
        let hs: Vec<_> = (0..2)
            .map(|_| {
                let (o, n) = (old.clone(), new.clone());
                std::thread::spawn(move || migrate_dir(&o, &n))
            })
            .collect();
        for h in hs {
            h.join().unwrap().unwrap();
        }
        assert!(new.join("state.json").exists());
        let leftovers = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".migrating-"))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn marker_write_tolerates_peer() {
        let tmp = tempfile::tempdir().unwrap();
        let new = tmp.path().join("new");
        let hs: Vec<_> = (0..8)
            .map(|_| {
                let (o, n) = (tmp.path().join("old"), new.clone());
                std::thread::spawn(move || {
                    crate::control::ensure_private_dir(&n)?;
                    write_marker(&n, true)?;
                    migrate_dir(&o, &n)
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap().unwrap();
        }
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(new.join(MARKER)).unwrap()).unwrap();
        assert_eq!(v["data"], true);
        assert!(mcp_done(&new));
        let tmps = fs::read_dir(&new).unwrap().flatten().count();
        assert_eq!(tmps, 1, "no stray tmp files");
    }

    #[test]
    fn merge_writes_marker_last() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, new) = (tmp.path().join("src"), tmp.path().join("new"));
        write(&src.join("state.json"), "s");
        write(&src.join(MARKER), "{}");
        write(&new.join("keep"), "k");
        merge_into(&src, &new).unwrap();
        assert!(new.join("state.json").exists());
        assert!(mcp_done(&new) == false && new.join(MARKER).exists());
        // The marker came from write_marker, not from the copied "{}".
        assert!(read_marker(&new).is_some());
    }

    // Failure injection: an unreadable source file (unix, non-root) makes the merge copy fail.
    #[cfg(unix)]
    #[test]
    fn merge_failure_leaves_no_marker() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (src, new) = (tmp.path().join("src"), tmp.path().join("new"));
        write(&src.join("a.json"), "a");
        write(&src.join("b.json"), "b");
        write(&new.join("keep"), "k");
        for f in ["a.json", "b.json"] {
            fs::set_permissions(src.join(f), fs::Permissions::from_mode(0o000)).unwrap();
        }
        let res = merge_into(&src, &new).map(|_| ());
        for f in ["a.json", "b.json"] {
            fs::set_permissions(src.join(f), fs::Permissions::from_mode(0o600)).unwrap();
        }
        if fs::File::open(src.join("a.json")).is_ok() && res.is_ok() {
            return; // running as root: permissions not enforced
        }
        assert!(res.is_err());
        assert!(!new.join(MARKER).exists());
    }
}
