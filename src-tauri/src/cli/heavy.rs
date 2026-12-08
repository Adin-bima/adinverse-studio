//! `adinverse-studio heavy -- <cmd…>`: waits for a heavy slot, then runs the command.
//!
//! With the GUI running the slot is leased over the control connection, which stays open
//! while the command runs; the lease ends with this process (exit, crash, kill). Without
//! the GUI the same `decide` rules run here on a local sample. In both modes this process
//! holds the exclusive lock on `heavy.slot<n>.lock` (app data folder) for the whole run,
//! released by the OS on exit, so the GUI and local gates count the same slots. The command
//! tree shares that lock (see `run_child`), so the slot is free only when the tree is gone.

use super::args::HeavyArgs;
use crate::control::{self, ControlConn, Reply, Request};
use crate::gate::slots::{self, lock_granted, try_lock_slot};
use crate::gate::lease::LeaseHolder;
use crate::gate::{Decision, GateName, GateState, HoldReason, Need, decide, reason_text};
use crate::memory::{Limits, LimitsCache, Sample, level, sample_once};
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;
use sysinfo::System;
use tokio::time::Instant;

/// Exit code when the GUI denies the slot (EX_TEMPFAIL).
pub const EXIT_DENIED: i32 = 75;
/// Exit code when the command cannot be started.
pub const EXIT_NOT_RUN: i32 = 127;
const PREFIX: &str = "[adinverse-studio heavy]";
/// At most one status line per this interval.
const PRINT_EVERY: Duration = Duration::from_secs(30);
/// Local mode re-samples this often (same as the GUI sampler).
const LOCAL_EVERY: Duration = Duration::from_secs(2);
/// The GUI sends `Waiting` every 30 s; silence longer than this means it is gone.
const REPLY_WAIT: Duration = Duration::from_secs(90);
/// After Ctrl+C the command gets this long to stop on its own before it is asked again.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// Debug builds only: fixed available memory instead of a real sample (tests, manual checks).
pub const FAKE_AVAIL_ENV: &str = "HERDR_SHELL_FAKE_AVAIL_MB";

/// `Some(mb)` from `HERDR_SHELL_FAKE_AVAIL_MB`; always `None` in release builds.
pub fn fake_avail(value: Option<&str>) -> Option<u64> {
    if cfg!(debug_assertions) { value?.trim().parse().ok() } else { None }
}

/// Machine memory sampled in this process (no per-session load).
pub struct LocalSampler {
    sys: Option<System>,
    fake: Option<u64>,
}

impl LocalSampler {
    pub fn new(fake: Option<u64>) -> Self {
        Self { sys: None, fake }
    }

    pub fn from_env() -> Self {
        Self::new(fake_avail(std::env::var(FAKE_AVAIL_ENV).ok().as_deref()))
    }

    pub fn sample(&mut self, l: &Limits) -> Sample {
        match self.fake {
            Some(mb) => Sample {
                at_ms: crate::memory::sampler::now_ms().max(1),
                avail_mb: mb,
                total_mb: mb,
                swap_free_mb: 0,
                level: level(mb, l),
                sessions: Vec::new(),
            },
            None => sample_once(self.sys.get_or_insert_with(System::new), l),
        }
    }
}

pub fn waiting_line(reason: &str, awaiting_user: bool) -> String {
    let user = if awaiting_user { " · menunggu keputusan user" } else { "" };
    format!("{PREFIX} menunggu: {reason}{user}")
}

/// Prints waiting lines, at most one per 30 s.
#[derive(Default)]
struct Printer {
    last: Option<Instant>,
}

impl Printer {
    fn due(last: Option<Instant>, now: Instant) -> bool {
        last.is_none_or(|t| now.duration_since(t) >= PRINT_EVERY)
    }

    fn is_due(&self) -> bool {
        Self::due(self.last, Instant::now())
    }

    fn print(&mut self, reason: &str, awaiting_user: bool) {
        let now = Instant::now();
        if Self::due(self.last, now) {
            eprintln!("{}", waiting_line(reason, awaiting_user));
            self.last = Some(now);
        }
    }
}

pub async fn run_heavy(args: HeavyArgs, data_dir: &Path, control: &str) -> i32 {
    run_heavy_with(args, data_dir, control, LocalSampler::from_env()).await
}

enum Gui {
    Granted(u8),
    Denied(String),
    /// GUI gone or not serving the gate: fall back to the local gate.
    Lost(String),
}

pub async fn run_heavy_with(args: HeavyArgs, data_dir: &Path, control: &str, mut sampler: LocalSampler) -> i32 {
    if args.cmd.is_empty() {
        eprintln!("Pakai: adinverse-studio heavy [--gate <nama>] [--expect <MB>] -- <perintah…>");
        return 2;
    }
    let gate = match GateName::parse(&args.gate) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{PREFIX} {e}");
            return 2;
        }
    };
    if gate.is_assistant() {
        eprintln!("{PREFIX} slot asisten diatur Adinverse Studio, tidak bisa lewat heavy");
        return 2;
    }
    let label = shell_words::join(&args.cmd);
    let mut printer = Printer::default();
    while let Some(mut conn) = control::connect(control).await {
        match gui_acquire(&mut conn, &gate, args.expect, label.clone(), &mut printer).await {
            // The connection and the slot lock stay until the command ends: that is the lease.
            Gui::Granted(n) => match lock_granted(data_dir, &gate, n).await {
                Ok(Some(file)) => {
                    record_holder(data_dir, &gate, n, &label, &std::env::vars().collect());
                    return run_child(&args.cmd, Some(conn), file).await;
                }
                Ok(None) => {
                    // Someone took the file after the GUI's check: hand the lease back
                    // and ask again; the GUI now sees the file as held.
                    eprintln!("{PREFIX} slot {n} dipakai proses lain, minta ulang");
                    drop(conn);
                    tokio::time::sleep(LOCAL_EVERY).await;
                }
                Err(e) => {
                    eprintln!("{PREFIX} gagal mengunci slot {gate}: {e}");
                    return 1;
                }
            },
            Gui::Denied(reason) => {
                eprintln!("{PREFIX} ditolak: {reason}");
                return EXIT_DENIED;
            }
            Gui::Lost(e) => {
                eprintln!("{PREFIX} {e}; memakai gerbang lokal");
                break;
            }
        }
    }
    let (n, slot) = match local_acquire(data_dir, &gate, args.expect, &mut sampler, &mut printer).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{PREFIX} gagal mengunci slot {gate}: {e}");
            return 1;
        }
    };
    record_holder(data_dir, &gate, n, &label, &std::env::vars().collect());
    run_child(&args.cmd, None, slot).await
}

/// Names this CLI as the holder of slot `n`, so a wait elsewhere can show who has it. A
/// failure only loses that display.
fn record_holder(dir: &Path, gate: &GateName, n: u8, label: &str, env: &HashMap<String, String>) {
    let get = |k: &str| env.get(k).filter(|v| !v.is_empty()).map(String::as_str);
    if let Err(e) = slots::write_holder(dir, gate, n, std::process::id(), label, get("HERDR_SESSION"), get("HERDR_PANE_ID")) {
        eprintln!("{PREFIX} gagal mencatat pemegang slot {n}: {e}");
    }
}

/// The pane this command runs in, from `HERDR_SESSION` and `HERDR_PANE_ID`; `None` unless both are set.
pub(super) fn holder_from_env(env: &HashMap<String, String>) -> Option<LeaseHolder> {
    let get = |k: &str| env.get(k).filter(|v| !v.is_empty()).cloned();
    Some(LeaseHolder { session: get("HERDR_SESSION")?, pane: get("HERDR_PANE_ID")? })
}

fn acquire_request(expect_mb: Option<u64>, label: String, gate: &GateName, holder: Option<LeaseHolder>) -> Request {
    Request::HeavyAcquire { expect_mb, label, gate: Some(gate.clone()), holder }
}

async fn gui_acquire(conn: &mut ControlConn, gate: &GateName, expect_mb: Option<u64>, label: String, printer: &mut Printer) -> Gui {
    let env: HashMap<String, String> = std::env::vars().collect();
    let req = acquire_request(expect_mb, label, gate, holder_from_env(&env));
    let mut reply = control::request(conn, &req).await;
    loop {
        match reply {
            Ok(Reply::Granted { slot }) if slot > 0 => return Gui::Granted(slot),
            Ok(Reply::Denied { reason }) => return Gui::Denied(reason),
            Ok(Reply::Waiting { reason, awaiting_user }) => printer.print(&reason, awaiting_user),
            Ok(Reply::Error { message }) => return Gui::Lost(message),
            Ok(other) => return Gui::Lost(format!("balasan tidak terduga: {other:?}")),
            Err(e) => return Gui::Lost(e),
        }
        reply = control::next_reply_timeout(conn, REPLY_WAIT).await;
    }
}

/// Waits (status line every 30 s, no dialog) until the rules allow a slot; returns the
/// locked slot file. Every existing slot file counts, also numbers above the current slot
/// count (GUI overrides, a lowered limit). Locks probed but not kept are released at once.
async fn local_acquire(
    dir: &Path,
    gate: &GateName,
    expect_mb: Option<u64>,
    sampler: &mut LocalSampler,
    printer: &mut Printer,
) -> io::Result<(u8, File)> {
    let need = Need::Slot { gate: gate.clone(), expect_mb };
    let mut cache = LimitsCache::default();
    loop {
        let limits = cache.get(dir);
        let mut free = Vec::new();
        let mut held = Vec::new();
        let max = limits.slots_for(gate);
        for n in slots::candidates(dir, gate, max) {
            match try_lock_slot(dir, gate, n)? {
                // Only numbers within the slot count are handed out.
                Some(f) if n <= max => free.push((n, f)),
                Some(_) => {}
                None => held.push(n),
            }
        }
        let g = GateState {
            in_use: [(gate.clone(), u8::try_from(held.len()).unwrap_or(u8::MAX))].into(),
            ..GateState::default()
        };
        let s = sampler.sample(&limits);
        match decide(&need, &s, &g, &limits, s.at_ms) {
            Decision::Allow { .. } if !free.is_empty() => return Ok(free.swap_remove(0)),
            Decision::Allow { .. } => {}
            Decision::Hold { reason } => {
                if printer.is_due() {
                    let mut text = reason_text(&reason);
                    if matches!(reason, HoldReason::Slots { .. }) {
                        text.push_str(&slots::holders_suffix(dir, gate, held.iter().copied()));
                    }
                    printer.print(&text, false);
                }
            }
        }
        drop(free);
        tokio::time::sleep(LOCAL_EVERY).await;
    }
}

/// Ctrl+C, and on Unix SIGTERM / SIGHUP.
async fn interrupted() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).ok();
        let mut hup = signal(SignalKind::hangup()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async { match term.as_mut() { Some(s) => { s.recv().await; } None => std::future::pending().await } } => {}
            _ = async { match hup.as_mut() { Some(s) => { s.recv().await; } None => std::future::pending().await } } => {}
        }
    }
    #[cfg(not(unix))]
    {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// After an interrupt: the command usually got the same Ctrl+C from the terminal, so give it
/// time to stop; then SIGTERM (Unix) and finally kill.
async fn stop_child(child: &mut tokio::process::Child) -> io::Result<std::process::ExitStatus> {
    if let Ok(r) = tokio::time::timeout(STOP_GRACE, child.wait()).await {
        return r;
    }
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // SAFETY: plain kill(2) on our own child's pid, which `child` has not reaped yet.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if let Ok(r) = tokio::time::timeout(STOP_GRACE, child.wait()).await {
            return r;
        }
    }
    child.kill().await?;
    child.wait().await
}

fn exit_code(status: io::Result<std::process::ExitStatus>) -> i32 {
    let Ok(status) = status else { return 1 };
    if let Some(c) = status.code() {
        return c;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return 128 + sig;
        }
    }
    1
}

fn spawn_error_text(prog: &str, e: &io::Error, windows: bool) -> String {
    let hint = if windows && e.kind() == io::ErrorKind::NotFound {
        ". Coba nama lengkap, mis. pnpm.cmd"
    } else {
        ""
    };
    format!("{PREFIX} gagal menjalankan {prog}: {e}{hint}")
}

/// Windows: a job object that kills every process in it when its last handle closes. The
/// handle lives in this process only (not inheritable), so when the CLI ends (exit, crash,
/// kill) the whole command tree goes with it and never runs outside the slot. The CLI puts
/// itself in the job before it spawns: a child is created inside the job, so there is no
/// moment where it (or a process it starts at once) runs outside.
#[cfg(windows)]
struct KillOnClose(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl KillOnClose {
    fn new() -> io::Result<Self> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        // SAFETY: plain Win32 calls; `info` outlives the call and its size is passed.
        unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = KillOnClose(h);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }

    /// Puts this process in the job; children created afterwards join it atomically.
    fn assign_self(&self) -> io::Result<()> {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: the job handle is open; GetCurrentProcess is a pseudo handle.
        if unsafe { AssignProcessToJobObject(self.0, GetCurrentProcess()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Fallback when `assign_self` failed: the child joins right after its creation.
    fn assign(&self, child: &tokio::process::Child) -> io::Result<()> {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        let Some(h) = child.raw_handle() else { return Ok(()) };
        // SAFETY: both handles are open; the child has not been reaped (`child` is alive).
        if unsafe { AssignProcessToJobObject(self.0, h.cast()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for KillOnClose {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateJobObjectW and is closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Runs `cmd` without a shell (argv as given), stdio inherited. `_lease` (GUI connection)
/// stays open until the command has ended.
///
/// The slot stays held as long as any process of the command tree runs:
/// - Unix: the child inherits the slot lock's file descriptor (the flock belongs to the
///   open file description), so the lock is released only when the last process holding it
///   exits, also after a SIGKILL of this CLI. Linux also stops the direct child when this
///   process dies (PDEATHSIG).
/// - Windows: this process joins a kill-on-close job object (held only here) before it spawns,
///   so the child starts inside the job and the tree ends with the CLI.
async fn run_child(cmd: &[String], _lease: Option<ControlConn>, slot: File) -> i32 {
    let mut std_cmd = std::process::Command::new(&cmd[0]);
    std_cmd.args(&cmd[1..]);
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        use std::os::unix::process::CommandExt;
        let fd = slot.as_raw_fd();
        // SAFETY: fcntl is async-signal-safe and only touches the child's descriptor table.
        unsafe {
            std_cmd.pre_exec(move || {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // If this process dies (SIGKILL) its lease is gone; take the command down with it so
        // it does not keep running outside the gate. Checked after prctl: if we died before
        // it took effect, the child is already re-parented and must not run. Grandchildren
        // are not signalled, but they keep the slot held through the inherited lock.
        let parent = std::process::id() as libc::pid_t;
        // SAFETY: prctl, getppid and _exit are async-signal-safe and touch no parent memory.
        unsafe {
            std_cmd.pre_exec(move || {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    let job = KillOnClose::new()
        .inspect_err(|e| eprintln!("{PREFIX} job object gagal dibuat: {e}; proses turunan tidak ikut dihentikan"))
        .ok();
    // Whether the child still has to be assigned after spawn (this process is not in the job).
    #[cfg(windows)]
    let assign_child = job.as_ref().is_some_and(|j| j.assign_self().is_err());
    let mut c = tokio::process::Command::from(std_cmd);
    c.kill_on_drop(true);
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            eprintln!("{}", spawn_error_text(&cmd[0], &e, cfg!(windows)));
            return EXIT_NOT_RUN;
        }
    };
    #[cfg(windows)]
    if assign_child
        && let Some(j) = &job
        && let Err(e) = j.assign(&child)
    {
        eprintln!("{PREFIX} job object gagal dipasang: {e}; proses turunan tidak ikut dihentikan");
    }
    let status = tokio::select! {
        s = child.wait() => s,
        _ = interrupted() => stop_child(&mut child).await,
    };
    drop(slot);
    exit_code(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{BoxFuture, ControlHandler, ReplySink, spawn_server};
    use std::sync::Arc;

    fn args(cmd: &[&str]) -> HeavyArgs {
        HeavyArgs { expect: None, gate: "heavy".into(), cmd: cmd.iter().map(|s| s.to_string()).collect() }
    }

    fn control_for(dir: &Path) -> String {
        // unique per test: Windows pipe names are global
        control::control_name(dir, &dir.file_name().unwrap().to_string_lossy().replace('.', ""))
    }

    #[test]
    fn waiting_line_format_and_throttle() {
        assert_eq!(waiting_line("memori LOW", false), "[adinverse-studio heavy] menunggu: memori LOW");
        assert_eq!(
            waiting_line("memori LOW", true),
            "[adinverse-studio heavy] menunggu: memori LOW · menunggu keputusan user"
        );
        let t = Instant::now();
        assert!(Printer::due(None, t));
        assert!(!Printer::due(Some(t), t + Duration::from_secs(29)));
        assert!(Printer::due(Some(t), t + Duration::from_secs(30)));
    }

    #[test]
    fn fake_avail_only_parses_numbers() {
        assert_eq!(fake_avail(Some("20000")), Some(20000));
        assert_eq!(fake_avail(Some("x")), None);
        assert_eq!(fake_avail(None), None);
        let s = LocalSampler::new(Some(3000)).sample(&Limits::default());
        assert!(s.at_ms > 0);
        assert_eq!(s.level, crate::memory::Level::Critical);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn heavy_cli_passes_exit_code_and_output() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let script = format!("echo hi > '{}'; exit 3", out.display());
        let code = run_heavy_with(args(&["sh", "-c", &script]), dir.path(), &control_for(dir.path()), LocalSampler::new(Some(20000))).await;
        assert_eq!(code, 3);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "hi\n");
        // Signals map to 128 + n.
        let code = run_heavy_with(args(&["sh", "-c", "kill -TERM $$"]), dir.path(), &control_for(dir.path()), LocalSampler::new(Some(20000))).await;
        assert_eq!(code, 128 + libc::SIGTERM);
        // Missing program.
        let code = run_heavy_with(args(&["/nonexistent/prog"]), dir.path(), &control_for(dir.path()), LocalSampler::new(Some(20000))).await;
        assert_eq!(code, EXIT_NOT_RUN);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn local_gate_waits_for_a_free_slot_lock() {
        let dir = tempfile::tempdir().unwrap();
        // Slot 7 lies above the slot count (an override, a lowered limit) and still counts.
        let s1 = try_lock_slot(dir.path(), &GateName::heavy(), 1).unwrap().unwrap();
        let s2 = try_lock_slot(dir.path(), &GateName::heavy(), 7).unwrap().unwrap();
        let d = dir.path().to_path_buf();
        let ctl = control_for(dir.path());
        let h = tokio::spawn(async move {
            run_heavy_with(args(&["true"]), &d, &ctl, LocalSampler::new(Some(20000))).await
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!h.is_finished(), "two slot files held: must wait");
        drop(s2);
        assert_eq!(h.await.unwrap(), 0);
        // The lock is released once the command is done; slot 7 is never handed out.
        // A child forked by a parallel test keeps a copy of the slot fd until its exec, so
        // poll with a bound instead of checking once.
        let t = std::time::Instant::now();
        while try_lock_slot(dir.path(), &GateName::heavy(), 2).unwrap().is_none() {
            assert!(t.elapsed() < Duration::from_secs(5), "slot 2 still held after the command ended");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        drop(s1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn local_gate_uses_the_named_gate_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(crate::memory::limits::LIMITS_FILE), r#"{"browserSlots":1}"#).unwrap();
        let b1 = try_lock_slot(dir.path(), &GateName::browser(), 1).unwrap().unwrap();
        let d = dir.path().to_path_buf();
        let ctl = control_for(dir.path());
        let mut a = args(&["true"]);
        a.gate = "browser".into();
        let h = tokio::spawn(async move { run_heavy_with(a, &d, &ctl, LocalSampler::new(Some(20000))).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!h.is_finished(), "browser slot held: must wait");
        assert!(!slots::is_held(dir.path(), &GateName::heavy(), 1), "heavy slot must stay free");
        drop(b1);
        assert_eq!(h.await.unwrap(), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn assistant_gate_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ran");
        let mut a = args(&["touch", &marker.to_string_lossy()]);
        a.gate = "assistant:fe".into();
        let ctl = control_for(dir.path());
        assert_eq!(run_heavy_with(a, dir.path(), &ctl, LocalSampler::new(Some(20000))).await, 2);
        assert!(!marker.exists());
        let mut bad = args(&["true"]);
        bad.gate = "Bad Gate".into();
        assert_eq!(run_heavy_with(bad, dir.path(), &ctl, LocalSampler::new(Some(20000))).await, 2);
    }

    #[test]
    fn holder_file_has_pane_from_env() {
        let dir = tempfile::tempdir().unwrap();
        let env: HashMap<String, String> =
            [("HERDR_SESSION", "kerja"), ("HERDR_PANE_ID", "w1:p2")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        record_holder(dir.path(), &GateName::heavy(), 1, "cargo test", &env);
        let text = std::fs::read_to_string(slots::holder_path(dir.path(), &GateName::heavy(), 1)).unwrap();
        assert_eq!(text.lines().nth(2), Some("kerja"));
        assert_eq!(text.lines().nth(3), Some("w1:p2"));
    }

    #[test]
    fn heavy_acquire_sends_holder_from_env() {
        use std::collections::HashMap;
        let env: HashMap<String, String> =
            [("HERDR_SESSION", "s"), ("HERDR_PANE_ID", "p")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        let holder = holder_from_env(&env);
        assert_eq!(holder, Some(LeaseHolder { session: "s".into(), pane: "p".into() }));
        let frame = serde_json::to_string(&acquire_request(None, "x".into(), &GateName::heavy(), holder)).unwrap();
        assert!(frame.contains(r#""holder":{"session":"s","pane":"p"}"#), "{frame}");
        let mut partial = env.clone();
        partial.remove("HERDR_PANE_ID");
        assert_eq!(holder_from_env(&partial), None);
        partial.insert("HERDR_PANE_ID".into(), String::new());
        assert_eq!(holder_from_env(&partial), None);
        let frame = serde_json::to_string(&acquire_request(None, "x".into(), &GateName::heavy(), holder_from_env(&HashMap::new()))).unwrap();
        assert!(!frame.contains("holder"), "{frame}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn gui_lease_on_browser_gate() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = control_for(dir.path());
        let sample = Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() };
        let (_tx, rx) = tokio::sync::watch::channel(sample);
        let gate = crate::gate::GateService::with_limits(
            rx,
            Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.path().to_path_buf(),
            Limits::default(),
        );
        let _srv = spawn_server(
            ctl.clone(),
            Arc::new(crate::control::handler::AppControl {
                reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()),
                memory: None,
                gate: Some(gate.clone()),
                queue: None,
                studio: None,
                caller_lookup: None,
                teams: None,
                favorites: None,
            }),
        );
        let marker = dir.path().join("running");
        let script = format!("touch '{}'; sleep 1", marker.display());
        let d = dir.path().to_path_buf();
        let c2 = ctl.clone();
        let mut a = args(&["sh", "-c", &script]);
        a.gate = "browser".into();
        let h = tokio::spawn(async move { run_heavy_with(a, &d, &c2, LocalSampler::new(Some(100))).await });
        let t = std::time::Instant::now();
        while !marker.exists() {
            assert!(t.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let u = gate.usage();
        assert_eq!(u.iter().find(|g| g.gate == GateName::browser()).unwrap().in_use, 1);
        assert!(slots::is_held(dir.path(), &GateName::browser(), 1));
        assert!(!slots::is_held(dir.path(), &GateName::heavy(), 1));
        assert_eq!(h.await.unwrap(), 0);
    }

    #[cfg(unix)]
    const TREE_DIR_ENV: &str = "HERDR_SHELL_TEST_TREE_DIR";

    /// Runs as the "CLI" in a child test process for `slot_held_until_the_tree_exits`; a
    /// no-op in a normal test run.
    #[cfg(unix)]
    #[test]
    fn tree_helper() {
        let Ok(dir) = std::env::var(TREE_DIR_ENV) else { return };
        let dir = std::path::PathBuf::from(dir);
        let marker = dir.join("started");
        // The grandchild sleep outlives its shell, which PDEATHSIG stops with the CLI.
        let script = format!("touch '{}'; sleep 4 & wait", marker.display());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let ctl = control_for(&dir);
        let code = rt.block_on(run_heavy_with(args(&["sh", "-c", &script]), &dir, &ctl, LocalSampler::new(Some(20000))));
        std::process::exit(code);
    }

    #[cfg(unix)]
    #[test]
    fn slot_held_until_the_tree_exits() {
        let dir = tempfile::tempdir().unwrap();
        let mut cli = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "cli::heavy::tests::tree_helper", "--nocapture", "--test-threads=1"])
            .env(TREE_DIR_ENV, dir.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let t = std::time::Instant::now();
        while !dir.path().join("started").exists() {
            assert!(t.elapsed() < Duration::from_secs(10), "command did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(slots::is_held(dir.path(), &GateName::heavy(), 1));
        // SIGKILL: no cleanup in the CLI.
        cli.kill().unwrap();
        cli.wait().unwrap();
        let killed = std::time::Instant::now();
        std::thread::sleep(Duration::from_millis(300));
        assert!(slots::is_held(dir.path(), &GateName::heavy(), 1), "grandchild still runs: slot must stay held");
        while slots::is_held(dir.path(), &GateName::heavy(), 1) {
            assert!(t.elapsed() < Duration::from_secs(15), "slot still held after the grandchild ended");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(killed.elapsed() >= Duration::from_secs(2), "released before the grandchild ended");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn local_gate_holds_on_low_memory() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_path_buf();
        let ctl = control_for(dir.path());
        let h = tokio::spawn(async move { run_heavy_with(args(&["true"]), &d, &ctl, LocalSampler::new(Some(3000))).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!h.is_finished(), "CRITICAL: never runs on its own");
        h.abort();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn gui_lease_is_held_while_the_command_runs() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = control_for(dir.path());
        let sample = Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() };
        let (_tx, rx) = tokio::sync::watch::channel(sample);
        let gate = crate::gate::GateService::with_limits(
            rx,
            Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.path().to_path_buf(),
            Limits::default(),
        );
        let _srv = spawn_server(
            ctl.clone(),
            Arc::new(crate::control::handler::AppControl {
                reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()),
                memory: None,
                gate: Some(gate.clone()),
                queue: None,
                studio: None,
                caller_lookup: None,
                teams: None,
                favorites: None,
            }),
        );
        let marker = dir.path().join("running");
        let script = format!("touch '{}'; sleep 1; exit 4", marker.display());
        let d = dir.path().to_path_buf();
        let c2 = ctl.clone();
        // The GUI path must not depend on the local sample: a CRITICAL fake proves it.
        let h = tokio::spawn(async move { run_heavy_with(args(&["sh", "-c", &script]), &d, &c2, LocalSampler::new(Some(100))).await });
        let t = std::time::Instant::now();
        while !marker.exists() {
            assert!(t.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(gate.state().in_use_of(&GateName::heavy()), 1);
        // The CLI holds the granted slot's file, so a local gate (GUI quit) sees it too.
        assert!(try_lock_slot(dir.path(), &GateName::heavy(), 1).unwrap().is_none());
        assert!(slots::is_held(dir.path(), &GateName::heavy(), 1));
        assert_eq!(h.await.unwrap(), 4);
        let t = std::time::Instant::now();
        while slots::is_held(dir.path(), &GateName::heavy(), 1) {
            assert!(t.elapsed() < Duration::from_secs(5), "slot 1 still held after the command ended");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let t = std::time::Instant::now();
        while gate.state().in_use_of(&GateName::heavy()) != 0 {
            assert!(t.elapsed() < Duration::from_secs(5), "lease not released");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    struct DenyAll;
    impl ControlHandler for DenyAll {
        fn handle(&self, _req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
            Box::pin(async move {
                out.send(Reply::Denied { reason: "penuh".into() }).await;
            })
        }
    }

    /// Replies `Error` (a GUI without the gate): the CLI falls back to the local gate.
    #[cfg(unix)]
    struct Broken;
    #[cfg(unix)]
    impl ControlHandler for Broken {
        fn handle(&self, _req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
            Box::pin(async move {
                out.send(Reply::Error { message: "rusak".into() }).await;
            })
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn lost_gui_fallback_counts_gui_granted_slot_files() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = control_for(dir.path());
        let _srv = spawn_server(ctl.clone(), Arc::new(Broken));
        // Two CLIs granted by the GUI hold their slot files.
        let s1 = try_lock_slot(dir.path(), &GateName::heavy(), 1).unwrap().unwrap();
        let s2 = try_lock_slot(dir.path(), &GateName::heavy(), 2).unwrap().unwrap();
        let d = dir.path().to_path_buf();
        let h = tokio::spawn(async move { run_heavy_with(args(&["true"]), &d, &ctl, LocalSampler::new(Some(20000))).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!h.is_finished(), "fallback must see both slots taken");
        drop(s1);
        assert_eq!(h.await.unwrap(), 0);
        drop(s2);
    }

    /// Grants slot 1, then slot 2 on the next request.
    struct GrantSeq(std::sync::atomic::AtomicU8);
    impl ControlHandler for GrantSeq {
        fn handle(&self, _req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            Box::pin(async move {
                if out.send(Reply::Granted { slot: n }).await {
                    out.closed().await;
                }
            })
        }
    }

    #[tokio::test]
    async fn granted_slot_held_elsewhere_is_requested_again() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = control_for(dir.path());
        let h = Arc::new(GrantSeq(Default::default()));
        let _srv = spawn_server(ctl.clone(), h.clone());
        let s1 = try_lock_slot(dir.path(), &GateName::heavy(), 1).unwrap().unwrap();
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        // Any program that exits 0 fast: the test binary listing no tests.
        let code = run_heavy_with(
            args(&[&exe, "--list", "--exact", "no_such_test"]),
            dir.path(),
            &ctl,
            LocalSampler::new(Some(20000)),
        )
        .await;
        assert_eq!(code, 0);
        assert_eq!(h.0.load(std::sync::atomic::Ordering::SeqCst), 2);
        drop(s1);
    }

    #[test]
    fn windows_not_found_hint() {
        let nf = io::Error::from(io::ErrorKind::NotFound);
        assert!(spawn_error_text("pnpm", &nf, true).ends_with(". Coba nama lengkap, mis. pnpm.cmd"));
        assert!(!spawn_error_text("pnpm", &nf, false).contains("Coba"));
        let other = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(!spawn_error_text("pnpm", &other, true).contains("Coba"));
    }

    #[tokio::test]
    async fn gui_denied_exits_75() {
        let dir = tempfile::tempdir().unwrap();
        let ctl = control_for(dir.path());
        let _srv = spawn_server(ctl.clone(), Arc::new(DenyAll));
        let code = run_heavy_with(args(&["true"]), dir.path(), &ctl, LocalSampler::new(Some(20000))).await;
        assert_eq!(code, EXIT_DENIED);
    }
}
