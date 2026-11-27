//! Slot lock files: `<gate>.slot<n>.lock` in the app data folder (`heavy.slot<n>.lock` for the
//! heavy gate). Whoever runs a gated command holds the exclusive lock of its slot for the whole run, in GUI and local mode
//! alike, so both gates (and a restarted GUI) see the same slots in use.

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use super::GateName;

pub fn slot_path(dir: &Path, gate: &GateName, n: u8) -> PathBuf {
    dir.join(format!("{}.slot{n}.lock", gate.file_stem()))
}

/// `Some(file)` holding the exclusive lock, `None` when another holder has it.
pub fn try_lock_slot(dir: &Path, gate: &GateName, n: u8) -> io::Result<Option<File>> {
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(slot_path(dir, gate, n))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Locks a slot the gate granted. A GUI probe holds a file for an instant, so retry
/// briefly (20 × 50 ms) before giving up; `None` when someone else keeps it.
pub async fn lock_granted(dir: &Path, gate: &GateName, n: u8) -> io::Result<Option<File>> {
    for _ in 0..20 {
        if let Some(f) = try_lock_slot(dir, gate, n)? {
            return Ok(Some(f));
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(None)
}

/// Who took slot `n`: `<gate>.slot<n>.holder` next to the lock file. A separate file because
/// Windows locks are mandatory: the locked file itself cannot be read while it is held.
pub fn holder_path(dir: &Path, gate: &GateName, n: u8) -> PathBuf {
    dir.join(format!("{}.slot{n}.holder", gate.file_stem()))
}

/// Longest command text kept in a holder file.
pub const HOLDER_CMD_MAX: usize = 80;

/// One line of at most `HOLDER_CMD_MAX` characters, control characters as spaces.
pub fn sanitize_cmd(cmd: &str) -> String {
    let one: String = cmd.chars().map(|c| if c.is_control() { ' ' } else { c }).take(HOLDER_CMD_MAX).collect();
    one.trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    pub cmd: String,
    /// Herdr session the caller ran in (`HERDR_SESSION`); `None` when unknown, including
    /// files written before this field existed.
    pub session: Option<String>,
    /// Herdr pane the caller ran in (`HERDR_PANE_ID`); `None` when unknown, including
    /// files with three lines or fewer.
    pub pane: Option<String>,
}

/// Records the process that took slot `n` (`<pid>\n<cmd>\n<session>\n<pane>`, last two lines optional); the slot lock must be held.
/// Written to a temporary file and renamed, so a reader never sees half of it. Not removed
/// on exit: a daemon left by the command may keep the slot, and this names its origin.
pub fn write_holder(
    dir: &Path,
    gate: &GateName,
    n: u8,
    pid: u32,
    cmd: &str,
    session: Option<&str>,
    pane: Option<&str>,
) -> io::Result<()> {
    let path = holder_path(dir, gate, n);
    let tmp = dir.join(format!("{}.slot{n}.holder.{pid}.tmp", gate.file_stem()));
    let text = format!(
        "{pid}\n{}\n{}\n{}\n",
        sanitize_cmd(cmd),
        session.map(sanitize_cmd).unwrap_or_default(),
        pane.map(sanitize_cmd).unwrap_or_default()
    );
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// The recorded holder of slot `n`, if the file is there and readable.
pub fn read_holder(dir: &Path, gate: &GateName, n: u8) -> Option<Holder> {
    let text = std::fs::read_to_string(holder_path(dir, gate, n)).ok()?;
    let mut lines = text.lines();
    let pid = lines.next()?.trim().parse::<u32>().ok().filter(|p| *p > 0)?;
    let cmd = sanitize_cmd(lines.next().unwrap_or(""));
    let session = Some(sanitize_cmd(lines.next().unwrap_or(""))).filter(|v| !v.is_empty());
    let pane = Some(sanitize_cmd(lines.next().unwrap_or(""))).filter(|v| !v.is_empty());
    Some(Holder { pid, cmd, session, pane })
}

/// Whether process `pid` still runs.
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(p) = libc::pid_t::try_from(pid) else { return false };
        if p <= 0 {
            return false;
        }
        // SAFETY: signal 0 only checks that the process exists and may be signalled.
        if unsafe { libc::kill(p, 0) } == 0 {
            return true;
        }
        io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        // SAFETY: plain Win32 calls; the handle is closed once.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code);
            CloseHandle(h);
            ok != 0 && code == STILL_ACTIVE as u32
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

/// "dipegang: <cmd> (pid N)", plus a note when that process is gone but the slot is still
/// held (a daemon it started kept the lock).
pub fn holder_text(h: &Holder, alive: bool) -> String {
    let cmd = if h.cmd.is_empty() { "?" } else { h.cmd.as_str() };
    let gone = if alive { "" } else { ", proses induk sudah selesai" };
    format!("dipegang: {cmd} (pid {}){gone}", h.pid)
}

/// `holder_text` of slot `n`, when its holder file can be read.
pub fn describe_holder(dir: &Path, gate: &GateName, n: u8) -> Option<String> {
    read_holder(dir, gate, n).map(|h| holder_text(&h, pid_alive(h.pid)))
}

/// " · <holder>; <holder>" for the given held slots, or "" when none is known.
pub fn holders_suffix(dir: &Path, gate: &GateName, held: impl IntoIterator<Item = u8>) -> String {
    let known: Vec<String> = held.into_iter().filter_map(|n| describe_holder(dir, gate, n)).collect();
    if known.is_empty() { String::new() } else { format!(" · {}", known.join("; ")) }
}

/// Slot numbers that have a lock file, whatever the current slot count is.
pub fn existing_slots(dir: &Path, gate: &GateName) -> BTreeSet<u8> {
    let Ok(rd) = std::fs::read_dir(dir) else { return BTreeSet::new() };
    let prefix = format!("{}.slot", gate.file_stem());
    rd.filter_map(|e| {
        let name = e.ok()?.file_name();
        let name = name.to_str()?;
        name.strip_prefix(prefix.as_str())?.strip_suffix(".lock")?.parse::<u8>().ok().filter(|n| *n > 0)
    })
    .collect()
}

/// Slots `1..=slots` plus every existing lock file.
pub fn candidates(dir: &Path, gate: &GateName, slots: u8) -> BTreeSet<u8> {
    let mut c = existing_slots(dir, gate);
    c.extend(1..=slots);
    c
}

/// Whether someone holds slot `n` (probe: lock and release at once). An I/O error counts
/// as free: it cannot be verified, and holding forever would be worse.
pub fn is_held(dir: &Path, gate: &GateName, n: u8) -> bool {
    match try_lock_slot(dir, gate, n) {
        Ok(Some(_probe)) => false,
        Ok(None) => true,
        Err(e) => {
            eprintln!("{}: {e}", slot_path(dir, gate, n).display());
            false
        }
    }
}

/// Held slots among `candidates(dir, slots)`, skipping `skip`.
pub fn held_slots(dir: &Path, gate: &GateName, slots: u8, skip: &BTreeSet<u8>) -> BTreeSet<u8> {
    candidates(dir, gate, slots).into_iter().filter(|n| !skip.contains(n) && is_held(dir, gate, *n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::GateName;
    use std::sync::{Mutex, MutexGuard};

    /// A spawned child shares every open lock file of this process until its exec, so a slot
    /// dropped meanwhile still reads as held. Tests that spawn, or check a slot after a drop,
    /// run one at a time.
    static FORK: Mutex<()> = Mutex::new(());

    fn no_fork() -> MutexGuard<'static, ()> {
        FORK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn existing_and_held() {
        let _fork = no_fork();
        let heavy = GateName::heavy();
        let dir = tempfile::tempdir().unwrap();
        assert!(existing_slots(dir.path(), &heavy).is_empty());
        let s5 = try_lock_slot(dir.path(), &heavy, 5).unwrap().unwrap();
        std::fs::write(dir.path().join("heavy.slotx.lock"), b"").unwrap();
        std::fs::write(dir.path().join("heavy.slot0.lock"), b"").unwrap();
        assert_eq!(existing_slots(dir.path(), &heavy), BTreeSet::from([5]));
        assert_eq!(candidates(dir.path(), &heavy, 2), BTreeSet::from([1, 2, 5]));
        assert_eq!(held_slots(dir.path(), &heavy, 2, &BTreeSet::new()), BTreeSet::from([5]));
        assert!(held_slots(dir.path(), &heavy, 2, &BTreeSet::from([5])).is_empty());
        // A probe does not keep the lock.
        assert!(!is_held(dir.path(), &heavy, 1));
        assert!(try_lock_slot(dir.path(), &heavy, 1).unwrap().is_some());
        drop(s5);
        assert!(held_slots(dir.path(), &heavy, 2, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn holder_file_names_the_process() {
        let heavy = GateName::heavy();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_holder(dir.path(), &heavy, 1), None);
        assert_eq!(holders_suffix(dir.path(), &heavy, [1]), "");
        let long = format!("cargo\tbuild\n{}", "x".repeat(200));
        write_holder(dir.path(), &heavy, 1, std::process::id(), &long, None, None).unwrap();
        let h = read_holder(dir.path(), &heavy, 1).unwrap();
        assert_eq!(h.pid, std::process::id());
        assert_eq!(h.cmd.chars().count(), HOLDER_CMD_MAX);
        assert!(h.cmd.starts_with("cargo build "), "{}", h.cmd);
        // The holder file is not a slot.
        assert!(existing_slots(dir.path(), &heavy).is_empty());
        // This test process runs: no "gone" note.
        let text = describe_holder(dir.path(), &heavy, 1).unwrap();
        assert!(text.starts_with("dipegang: cargo build ") && text.ends_with(&format!("(pid {})", h.pid)), "{text}");
        assert_eq!(
            holder_text(&Holder { pid: 42, cmd: "sccache --start-server".into(), session: None, pane: None }, false),
            "dipegang: sccache --start-server (pid 42), proses induk sudah selesai"
        );
        assert_eq!(holders_suffix(dir.path(), &heavy, [1, 2]), format!(" · {text}"));
    }

    #[test]
    fn holder_file_keeps_pane() {
        let heavy = GateName::heavy();
        let dir = tempfile::tempdir().unwrap();
        write_holder(dir.path(), &heavy, 1, 7, "cargo test", Some("kerja"), Some("w1:p2")).unwrap();
        let h = read_holder(dir.path(), &heavy, 1).unwrap();
        assert_eq!((h.session.as_deref(), h.pane.as_deref()), (Some("kerja"), Some("w1:p2")));
        std::fs::write(holder_path(dir.path(), &heavy, 2), "42\ncargo test\nkerja\n").unwrap();
        let old = read_holder(dir.path(), &heavy, 2).unwrap();
        assert_eq!((old.session.as_deref(), old.pane), (Some("kerja"), None));
    }

    #[test]
    fn holder_session_is_optional_and_old_files_read_as_unknown() {
        let heavy = GateName::heavy();
        let dir = tempfile::tempdir().unwrap();
        write_holder(dir.path(), &heavy, 1, 7, "cargo test", Some("kerja"), None).unwrap();
        let h = read_holder(dir.path(), &heavy, 1).unwrap();
        assert_eq!((h.cmd.as_str(), h.session.as_deref()), ("cargo test", Some("kerja")));
        write_holder(dir.path(), &heavy, 2, 8, "cargo test", None, None).unwrap();
        assert_eq!(read_holder(dir.path(), &heavy, 2).unwrap().session, None);
        // Old format: pid and command only.
        std::fs::write(holder_path(dir.path(), &heavy, 3), "9\nsccache --start-server\n").unwrap();
        let old = read_holder(dir.path(), &heavy, 3).unwrap();
        assert_eq!((old.pid, old.cmd.as_str(), old.session), (9, "sccache --start-server", None));
    }

    #[test]
    fn gates_have_separate_files() {
        let dir = tempfile::tempdir().unwrap();
        let (heavy, browser) = (GateName::heavy(), GateName::browser());
        let _b1 = try_lock_slot(dir.path(), &browser, 1).unwrap().unwrap();
        assert!(slot_path(dir.path(), &browser, 1).to_string_lossy().ends_with("browser.slot1.lock"));
        assert!(existing_slots(dir.path(), &heavy).is_empty());
        assert_eq!(existing_slots(dir.path(), &browser), BTreeSet::from([1]));
        assert!(!is_held(dir.path(), &heavy, 1));
        assert!(is_held(dir.path(), &browser, 1));
    }

    #[test]
    fn assistant_gate_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let fe = GateName::parse("assistant:fe").unwrap();
        assert!(slot_path(dir.path(), &fe, 2).to_string_lossy().ends_with("assistant-fe.slot2.lock"));
        let _l = try_lock_slot(dir.path(), &fe, 2).unwrap().unwrap();
        assert_eq!(existing_slots(dir.path(), &fe), BTreeSet::from([2]));
        assert!(existing_slots(dir.path(), &GateName::parse("fe").unwrap()).is_empty());
        assert!(existing_slots(dir.path(), &GateName::heavy()).is_empty());
    }

    #[test]
    fn pid_alive_sees_self_and_not_a_finished_child() {
        let _fork = no_fork();
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(0));
        let mut child = std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" })
            .args(if cfg!(windows) { &["/C", "exit"][..] } else { &[][..] })
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!pid_alive(pid), "a reaped child is gone");
    }
}
