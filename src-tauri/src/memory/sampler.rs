use super::level::{Level, level};
use super::limits::{Limits, SharedLimits};
use crate::app::registry::{Emitter, Registry, SessionPanes};
use crate::herdr::call;
use crate::model::AgentStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub const EV_MEMORY: &str = "memory-sample";
const SAMPLE_EVERY: Duration = Duration::from_secs(2);
/// 10 minutes at one sample per 2 s.
const HISTORY_POINTS: usize = 300;
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(1);
/// All lookups of one resolver round together.
const LOOKUP_ROUND_CAP: Duration = Duration::from_secs(2);
const MAX_LOOKUPS_PER_ROUND: usize = 16;
/// Recovering to a better level needs this much more than the threshold.
const HYSTERESIS_MB: u64 = 256;
/// No second alert for the same level within this time.
const ALERT_COOLDOWN_MS: u64 = 5 * 60_000;
/// A pane whose `pane.process_info` failed is asked again after this long.
const RETRY_LOOKUP_MS: u64 = 30_000;
const MB: u64 = 1024 * 1024;
/// Per-session load (the process table) is refreshed this often while nobody looks at it;
/// every sample while the queue panel or the memory tooltip is open.
const IDLE_SCAN_EVERY_MS: u64 = 15_000;
/// A hidden window gets `memory-sample` only when avail moved more than this or the level
/// changed.
const HIDDEN_EMIT_DELTA_MB: u64 = 64;

/// What the window shows, so the sampler can do less while nobody looks.
pub struct UiActivity {
    visible: AtomicBool,
    /// Bits of `UiDetail`: views that show per-session load.
    detail: AtomicU8,
}

#[derive(Debug, Clone, Copy)]
pub enum UiDetail {
    QueuePanel = 1,
    MemoryTip = 2,
}

impl Default for UiActivity {
    fn default() -> Self {
        Self { visible: AtomicBool::new(true), detail: AtomicU8::new(0) }
    }
}

impl UiActivity {
    pub fn set_visible(&self, v: bool) {
        self.visible.store(v, Ordering::Relaxed);
    }

    pub fn set_detail(&self, d: UiDetail, open: bool) {
        if open {
            self.detail.fetch_or(d as u8, Ordering::Relaxed);
        } else {
            self.detail.fetch_and(!(d as u8), Ordering::Relaxed);
        }
    }

    pub fn visible(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    /// The queue panel or the memory tooltip is open (only counts while visible).
    pub fn wants_detail(&self) -> bool {
        self.visible() && self.detail.load(Ordering::Relaxed) != 0
    }
}

/// Whether this sample refreshes the process table.
fn scan_due(has_panes: bool, detail: bool, last_scan_ms: Option<u64>, now_ms: u64) -> bool {
    has_panes && (detail || last_scan_ms.is_none_or(|t| now_ms.saturating_sub(t) >= IDLE_SCAN_EVERY_MS))
}

/// Whether `memory-sample` goes to the webview: always while visible, else only on a level
/// change or a move of more than 64 MB since the last emitted sample.
fn emit_due(visible: bool, last: Option<(u64, Level)>, s: &Sample) -> bool {
    visible || last.is_none_or(|(avail, lv)| lv != s.level || avail.abs_diff(s.avail_mb) > HIDDEN_EMIT_DELTA_MB)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLoad {
    pub session: String,
    pub rss_mb: u64,
    pub panes_counted: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub at_ms: u64,
    pub avail_mb: u64,
    pub total_mb: u64,
    pub swap_free_mb: u64,
    pub level: Level,
    pub sessions: Vec<SessionLoad>,
}

/// `sample.at_ms == 0` means the sampler has not produced its first sample yet.
/// Sample plus the last 10 minutes of `(at_ms, avail_mb)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
    pub sample: Sample,
    pub history: Vec<(u64, u64)>,
}

/// Ring of `(at_ms, avail_mb)` shared between the sampler and the control handler.
#[derive(Default)]
pub struct History(Mutex<VecDeque<(u64, u64)>>);

impl History {
    pub fn push(&self, at_ms: u64, avail_mb: u64) {
        let mut h = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if h.len() == HISTORY_POINTS {
            h.pop_front();
        }
        h.push_back((at_ms, avail_mb));
    }

    pub fn points(&self) -> Vec<(u64, u64)> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).iter().copied().collect()
    }
}

/// What the rest of the app reads: latest sample and history.
#[derive(Clone)]
pub struct MemoryWatch {
    pub rx: watch::Receiver<Sample>,
    pub history: Arc<History>,
}

impl MemoryStatus {
    pub fn is_ready(&self) -> bool {
        self.sample.at_ms > 0
    }
}

impl MemoryWatch {
    pub fn status(&self) -> MemoryStatus {
        MemoryStatus { sample: self.rx.borrow().clone(), history: self.history.points() }
    }
}

/// Desktop alert without a target (entering LOW or CRITICAL).
pub trait MemoryNotifier: Send + Sync {
    fn alert(&self, title: &str, body: &str);
    /// Like `alert`, filed under `kind` in the notification inbox where that is supported.
    fn alert_kind(&self, _kind: crate::inbox::EntryKind, title: &str, body: &str) {
        self.alert(title, body);
    }
}

/// Process tree by parent link. Only processes that stay in the shell's tree are counted:
/// a daemon that detached (setsid, double fork) is re-parented to init and is not counted.
/// Threads (Linux task entries) are skipped so RSS is never counted once per thread.
fn children_map(sys: &System) -> HashMap<Pid, Vec<Pid>> {
    let mut map: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, p) in sys.processes() {
        if p.thread_kind().is_some() {
            continue;
        }
        if let Some(parent) = p.parent() {
            map.entry(parent).or_default().push(*pid);
        }
    }
    map
}

/// `root` and all its descendants that exist in `sys`.
fn tree_pids(sys: &System, map: &HashMap<Pid, Vec<Pid>>, root: Pid) -> Vec<Pid> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        if sys.process(pid).is_some() {
            out.push(pid);
        }
        if let Some(kids) = map.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    out
}

/// Sum of RSS (bytes) of `root_pid` and all its descendants.
pub fn tree_rss(sys: &System, root_pid: u32) -> u64 {
    let map = children_map(sys);
    tree_pids(sys, &map, Pid::from_u32(root_pid))
        .iter()
        .filter_map(|p| sys.process(*p))
        .map(|p| p.memory())
        .sum()
}

fn load_with(
    sys: &System,
    map: &HashMap<Pid, Vec<Pid>>,
    session: &str,
    panes: &[(u32, AgentStatus)],
) -> SessionLoad {
    let mut counted = HashSet::new();
    let mut panes_counted = 0;
    for (pid, status) in panes {
        // Idle agent CLIs hold memory but do no work: not load.
        if matches!(status, AgentStatus::Idle | AgentStatus::Done) {
            continue;
        }
        panes_counted += 1;
        counted.extend(tree_pids(sys, map, Pid::from_u32(*pid)));
    }
    let rss: u64 = counted.iter().filter_map(|p| sys.process(*p)).map(|p| p.memory()).sum();
    SessionLoad { session: session.to_string(), rss_mb: rss / MB, panes_counted }
}

/// Load of one session; panes whose agent is `idle` or `done` are skipped. A process shared by
/// two panes counts once.
pub fn session_load(sys: &System, session: &str, panes: &[(u32, AgentStatus)]) -> SessionLoad {
    load_with(sys, &children_map(sys), session, panes)
}

/// Shell PID of a pane from the `pane.process_info` reply.
pub fn parse_shell_pid(v: &Value) -> Option<u32> {
    let info = v.get("process_info").unwrap_or(v);
    u32::try_from(info.get("shell_pid")?.as_u64()?).ok()
}

enum Lookup {
    /// PID and its start time, filled in on first sight so a reused PID is noticed.
    Found(u32, Option<u64>),
    Failed(u64),
}

/// Shell PIDs per `(session, pane id)`, fetched once when a pane first shows up.
#[derive(Default)]
struct ShellPids(HashMap<(String, String), Lookup>);

impl ShellPids {
    fn needs_lookup(&self, session: &str, pane: &str, now_ms: u64) -> bool {
        match self.0.get(&(session.to_string(), pane.to_string())) {
            None => true,
            Some(Lookup::Found(..)) => false,
            Some(Lookup::Failed(at)) => now_ms.saturating_sub(*at) >= RETRY_LOOKUP_MS,
        }
    }

    fn record(&mut self, session: &str, pane: &str, pid: Option<u32>, now_ms: u64) {
        let v = pid.map_or(Lookup::Failed(now_ms), |p| Lookup::Found(p, None));
        self.0.insert((session.to_string(), pane.to_string()), v);
    }

    /// Forgets panes that no longer exist.
    fn forget_gone(&mut self, live: &[SessionPanes]) {
        let keep: HashSet<(&str, &str)> = live
            .iter()
            .flat_map(|s| s.panes.iter().map(|(id, _)| (s.session.as_str(), id.as_str())))
            .collect();
        self.0.retain(|(s, p), _| keep.contains(&(s.as_str(), p.as_str())));
    }

    /// Drops cached PIDs whose process is gone or was replaced (start time changed); the
    /// resolver then asks herdr again.
    fn validate(&mut self, sys: &System) {
        self.0.retain(|_, l| {
            let Lookup::Found(pid, start) = l else { return true };
            let Some(p) = sys.process(Pid::from_u32(*pid)) else { return false };
            match start {
                None => {
                    *start = Some(p.start_time());
                    true
                }
                Some(t) => *t == p.start_time(),
            }
        });
    }

    fn needed(&self, live: &[SessionPanes], now_ms: u64) -> Vec<(String, PathBuf, String)> {
        live.iter()
            .flat_map(|s| s.panes.iter().map(move |(id, _)| (s, id)))
            .filter(|(s, id)| self.needs_lookup(&s.session, id, now_ms))
            .map(|(s, id)| (s.session.clone(), s.socket.clone(), id.clone()))
            .take(MAX_LOOKUPS_PER_ROUND)
            .collect()
    }

    fn resolve(&self, live: &[SessionPanes]) -> Vec<(String, Vec<(u32, AgentStatus)>)> {
        live.iter()
            .map(|s| {
                let panes = s
                    .panes
                    .iter()
                    .filter_map(|(id, st)| match self.0.get(&(s.session.clone(), id.clone())) {
                        Some(Lookup::Found(pid, _)) => Some((*pid, *st)),
                        _ => None,
                    })
                    .collect();
                (s.session.clone(), panes)
            })
            .collect()
    }
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `5,1` style: one decimal, comma separator.
pub fn gb_text(mb: u64) -> String {
    format!("{:.1}", mb as f64 / 1024.0).replace('.', ",")
}

/// Memory plus, only when `with_processes`, the process table (RSS only, no threads).
fn refresh(sys: &mut System, with_processes: bool) {
    sys.refresh_memory();
    if with_processes {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().without_tasks(),
        );
    }
}

/// Physical RAM in MB; 0 (unreadable) gives `None`.
pub fn total_mb_from_bytes(bytes: u64) -> Option<u64> {
    let mb = bytes / MB;
    (mb > 0).then_some(mb)
}

/// Reads total RAM directly (memory only, no process scan).
pub fn total_ram_mb() -> Option<u64> {
    let mut sys = System::new();
    sys.refresh_memory();
    total_mb_from_bytes(sys.total_memory())
}

fn build_sample(
    sys: &System,
    at_ms: u64,
    limits: &Limits,
    sessions: &[(String, Vec<(u32, AgentStatus)>)],
) -> Sample {
    // Level is set by the caller's `LevelTracker`; this is only the raw level.
    let avail_mb = sys.available_memory() / MB;
    let map = children_map(sys);
    Sample {
        at_ms,
        avail_mb,
        total_mb: sys.total_memory() / MB,
        swap_free_mb: sys.free_swap() / MB,
        level: level(avail_mb, limits),
        sessions: sessions.iter().map(|(name, panes)| load_with(sys, &map, name, panes)).collect(),
    }
}

/// One machine-memory sample without per-session load, for the CLI/MCP when the GUI is not
/// running. `at_ms` is never 0, so the result always counts as a real sample.
pub fn sample_once(sys: &mut System, limits: &Limits) -> Sample {
    refresh(sys, false);
    build_sample(sys, now_ms().max(1), limits, &[])
}

/// Level with hysteresis and alert cooldown. Getting worse is immediate; getting better needs
/// `HYSTERESIS_MB` over the threshold, so a value hovering at a boundary does not flap.
#[derive(Default)]
struct LevelTracker {
    current: Option<Level>,
    last_alert: HashMap<Level, u64>,
}

fn rank(l: Level) -> u8 {
    match l {
        Level::Ok => 0,
        Level::Tight => 1,
        Level::Low => 2,
        Level::Critical => 3,
    }
}

impl LevelTracker {
    /// New level plus an alert (title, body) only on escalation into LOW or CRITICAL that is
    /// not within the cooldown of the previous alert for that level. Recovery is silent.
    fn update(&mut self, avail_mb: u64, limits: &Limits, now_ms: u64) -> (Level, Option<(String, String)>) {
        let raw = level(avail_mb, limits);
        let prev = self.current;
        let next = match prev {
            None => raw,
            Some(c) if rank(raw) > rank(c) => raw,
            Some(c) => {
                let recovered = level(avail_mb.saturating_sub(HYSTERESIS_MB), limits);
                if rank(recovered) < rank(c) { recovered } else { c }
            }
        };
        self.current = Some(next);
        let escalated = prev.is_none_or(|p| rank(next) > rank(p));
        if !escalated || !matches!(next, Level::Low | Level::Critical) {
            return (next, None);
        }
        if let Some(at) = self.last_alert.get(&next)
            && now_ms.saturating_sub(*at) < ALERT_COOLDOWN_MS
        {
            return (next, None);
        }
        self.last_alert.insert(next, now_ms);
        let text = format!("Memori {}: tersedia {} GB", next.label(), gb_text(avail_mb));
        (next, Some((format!("Memori {}", next.label()), text)))
    }
}

async fn lookup_shell_pid(socket: &std::path::Path, pane: &str) -> Option<u32> {
    let r = tokio::time::timeout(LOOKUP_TIMEOUT, call(socket, "pane.process_info", json!({"pane_id": pane})))
        .await
        .ok()?
        .ok()?;
    parse_shell_pid(&r)
}

type Needed = (String, PathBuf, String);

/// Runs all lookups concurrently. Lookups still running at `cap` are dropped and reported
/// as `None`, so the caller records them as failed and retries them later.
async fn run_lookups<F, Fut>(needed: Vec<Needed>, f: F, cap: Duration) -> Vec<(String, String, Option<u32>)>
where
    F: Fn(PathBuf, String) -> Fut,
    Fut: std::future::Future<Output = Option<u32>> + Send + 'static,
{
    let mut pending: HashSet<(String, String)> =
        needed.iter().map(|(s, _, p)| (s.clone(), p.clone())).collect();
    let mut set = tokio::task::JoinSet::new();
    for (session, socket, pane) in needed {
        let fut = f(socket, pane.clone());
        set.spawn(async move { (session, pane, fut.await) });
    }
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + cap;
    while let Ok(Some(Ok(r))) = tokio::time::timeout_at(deadline, set.join_next()).await {
        pending.remove(&(r.0.clone(), r.1.clone()));
        out.push(r);
    }
    out.extend(pending.into_iter().map(|(s, p)| (s, p, None)));
    out
}

struct AbortOnDrop(JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Fetches shell PIDs of new panes, off the sampling path. The lock is never held across an await.
fn spawn_resolver(reg: Arc<Registry>, pids: Arc<Mutex<ShellPids>>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(SAMPLE_EVERY);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let live = reg.pane_snapshot();
            let needed = {
                let mut p = pids.lock().unwrap_or_else(|e| e.into_inner());
                p.forget_gone(&live);
                p.needed(&live, now_ms())
            };
            if needed.is_empty() {
                continue;
            }
            let found = run_lookups(needed, |sock, pane| async move { lookup_shell_pid(&sock, &pane).await }, LOOKUP_ROUND_CAP).await;
            let mut p = pids.lock().unwrap_or_else(|e| e.into_inner());
            for (session, pane, pid) in found {
                p.record(&session, &pane, pid, now_ms());
            }
        }
    })
}

/// Samples every 2 s: machine memory and, when due (`scan_due`), process load per attached
/// session. Emits `memory-sample` (when due, `emit_due`) and notifies when the level
/// escalates into LOW or CRITICAL. The watch channel gets every sample.
pub fn spawn_sampler(
    reg: Arc<Registry>,
    emitter: Arc<dyn Emitter>,
    notifier: Arc<dyn MemoryNotifier>,
    history: Arc<History>,
    ui: Arc<UiActivity>,
    limits: Arc<SharedLimits>,
) -> (JoinHandle<()>, watch::Receiver<Sample>) {
    let (tx, rx) = watch::channel(Sample::default());
    let handle = tokio::spawn(async move {
        let pids = Arc::new(Mutex::new(ShellPids::default()));
        let _resolver = AbortOnDrop(spawn_resolver(reg.clone(), pids.clone()));
        let sys = Arc::new(Mutex::new(System::new()));
        let mut tracker = LevelTracker::default();
        let mut last_scan: Option<u64> = None;
        let mut last_loads: Vec<SessionLoad> = Vec::new();
        let mut last_emit: Option<(u64, Level)> = None;
        let mut ticker = tokio::time::interval(SAMPLE_EVERY);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let live = reg.pane_snapshot();
            let (pids2, sys2, limits2) = (pids.clone(), sys.clone(), limits.clone());
            let detail = ui.wants_detail();
            let sample = tokio::task::spawn_blocking(move || {
                let mut sys = sys2.lock().unwrap_or_else(|p| p.into_inner());
                let mut pids = pids2.lock().unwrap_or_else(|p| p.into_inner());
                let sessions = pids.resolve(&live);
                // No pane with a known shell: skip the process table entirely.
                let has_panes = sessions.iter().any(|(_, p)| !p.is_empty());
                let at = now_ms();
                let scan = scan_due(has_panes, detail, last_scan, at);
                refresh(&mut sys, scan);
                if scan {
                    pids.validate(&sys);
                }
                let limits = limits2.refresh();
                let s = if scan || !has_panes {
                    build_sample(&sys, at, &limits, &sessions)
                } else {
                    build_sample(&sys, at, &limits, &[])
                };
                (s, limits, scan, has_panes)
            })
            .await;
            let Ok((mut sample, limits, scanned, has_panes)) = sample else { continue };
            if scanned {
                last_scan = Some(sample.at_ms);
                last_loads = sample.sessions.clone();
            } else if has_panes {
                // Between scans the last per-session load stands.
                sample.sessions = last_loads.clone();
            } else {
                last_scan = None;
            }
            let (lvl, alert) = tracker.update(sample.avail_mb, &limits, sample.at_ms);
            sample.level = lvl;
            if let Some((title, body)) = alert {
                // The desktop notification talks D-Bus synchronously on Linux.
                let n = notifier.clone();
                tokio::task::spawn_blocking(move || n.alert(&title, &body));
            }
            history.push(sample.at_ms, sample.avail_mb);
            if emit_due(ui.visible(), last_emit, &sample)
                && let Ok(v) = serde_json::to_value(&sample)
            {
                last_emit = Some((sample.avail_mb, sample.level));
                emitter.emit(EV_MEMORY, v);
            }
            let _ = tx.send(sample);
        }
    });
    (handle, rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_mb_from_bytes_zero_is_none() {
        assert_eq!(total_mb_from_bytes(0), None);
        assert_eq!(total_mb_from_bytes(8 * 1024 * MB), Some(8 * 1024));
    }

    fn refreshed() -> System {
        let mut sys = System::new();
        refresh(&mut sys, true);
        sys
    }

    #[cfg(unix)]
    struct Kill(std::process::Child);
    #[cfg(unix)]
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(unix)]
    fn spawn_tree() -> (Kill, Vec<u32>) {
        // `; true` keeps the shell from exec-ing the last sleep, so it has two children.
        let child = std::process::Command::new("sh")
            .args(["-c", "sleep 5 & sleep 5; true"])
            .spawn()
            .unwrap();
        let root = child.id();
        (Kill(child), vec![root])
    }

    #[cfg(unix)]
    fn wait_for_tree(root: u32) -> System {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let sys = refreshed();
            let n = tree_pids(&sys, &children_map(&sys), Pid::from_u32(root)).len();
            if n >= 3 || std::time::Instant::now() > deadline {
                return sys;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn tree_rss_counts_children_of_self() {
        let (_guard, ids) = spawn_tree();
        let root = ids[0];
        let sys = wait_for_tree(root);
        let pids = tree_pids(&sys, &children_map(&sys), Pid::from_u32(root));
        assert!(pids.len() >= 3, "root + 2 sleeps, got {pids:?}");
        let own = sys.process(Pid::from_u32(root)).unwrap().memory();
        assert!(tree_rss(&sys, root) > own);
    }

    #[cfg(unix)]
    #[test]
    fn idle_agent_panes_not_counted() {
        let (_g1, a) = spawn_tree();
        let (_g2, b) = spawn_tree();
        let sys = wait_for_tree(b[0]);
        let sys = if sys.process(Pid::from_u32(a[0])).is_some() { sys } else { refreshed() };
        let l = session_load(&sys, "s", &[(a[0], AgentStatus::Working), (b[0], AgentStatus::Idle)]);
        assert_eq!(l.panes_counted, 1);
        let l = session_load(&sys, "s", &[(a[0], AgentStatus::Done), (b[0], AgentStatus::Idle)]);
        assert_eq!((l.panes_counted, l.rss_mb), (0, 0));
        let both = session_load(&sys, "s", &[(a[0], AgentStatus::Working), (a[0], AgentStatus::Blocked)]);
        let one = session_load(&sys, "s", &[(a[0], AgentStatus::Working)]);
        assert_eq!(both.rss_mb, one.rss_mb, "same shell twice counts once");
    }

    #[test]
    fn own_process_has_memory() {
        let sys = refreshed();
        assert!(tree_rss(&sys, std::process::id()) > 0);
        assert!(sys.total_memory() > 0);
    }

    #[test]
    fn shell_pid_parsing() {
        assert_eq!(parse_shell_pid(&json!({"process_info": {"shell_pid": 42}})), Some(42));
        assert_eq!(parse_shell_pid(&json!({"shell_pid": 7})), Some(7));
        assert_eq!(parse_shell_pid(&json!({"process_info": {}})), None);
    }

    fn live(panes: &[&str]) -> Vec<SessionPanes> {
        vec![SessionPanes {
            session: "s".into(),
            socket: "/x".into(),
            panes: panes.iter().map(|p| (p.to_string(), AgentStatus::Working)).collect(),
        }]
    }

    #[test]
    fn shell_pid_cache_looks_up_once_retries_failures_and_forgets_gone_panes() {
        let mut c = ShellPids::default();
        assert!(c.needs_lookup("s", "p1", 0));
        c.record("s", "p1", Some(10), 0);
        assert!(!c.needs_lookup("s", "p1", 1_000_000));
        c.record("s", "p2", None, 1_000);
        assert!(!c.needs_lookup("s", "p2", 2_000));
        assert!(c.needs_lookup("s", "p2", 1_000 + RETRY_LOOKUP_MS));
        let l = live(&["p1", "p2"]);
        assert_eq!(c.resolve(&l)[0].1, vec![(10, AgentStatus::Working)]);
        c.forget_gone(&live(&["p2"]));
        assert!(c.needs_lookup("s", "p1", 0));
    }

    #[test]
    fn history_keeps_last_300() {
        let h = History::default();
        for i in 0..350 {
            h.push(i, i * 2);
        }
        let p = h.points();
        assert_eq!(p.len(), 300);
        assert_eq!(p[0], (50, 100));
    }

    fn avail(t: &mut LevelTracker, mb: u64, now: u64) -> (Level, bool) {
        let (l, a) = t.update(mb, &Limits::default(), now);
        (l, a.is_some())
    }

    #[test]
    fn escalation_alerts_recovery_is_silent() {
        let mut t = LevelTracker::default();
        assert_eq!(avail(&mut t, 9000, 0), (Level::Ok, false));
        assert_eq!(avail(&mut t, 7000, 1), (Level::Tight, false));
        let (l, a) = t.update(5222, &Limits::default(), 2);
        assert_eq!(l, Level::Low);
        assert_eq!(a.unwrap().1, "Memori LOW: tersedia 5,1 GB");
        assert_eq!(avail(&mut t, 3000, 3), (Level::Critical, true));
        assert_eq!(avail(&mut t, 9000, 4), (Level::Ok, false));
        assert_eq!(gb_text(5222), "5,1");
        let mut t = LevelTracker::default();
        assert_eq!(avail(&mut t, 100, 0), (Level::Critical, true), "first sample already critical");
    }

    #[test]
    fn flapping_around_threshold_holds_level_and_cooldown_limits_alerts() {
        let mut t = LevelTracker::default();
        assert_eq!(avail(&mut t, 7000, 0).0, Level::Tight);
        // Dips under 6144 escalate once, hovering back up to 6300 stays LOW (needs 6144 + 256).
        assert_eq!(avail(&mut t, 6100, 2_000), (Level::Low, true));
        assert_eq!(avail(&mut t, 6300, 4_000), (Level::Low, false));
        assert_eq!(avail(&mut t, 6100, 6_000), (Level::Low, false));
        assert_eq!(avail(&mut t, 6400, 8_000), (Level::Tight, false));
        // Back to LOW within the cooldown: no second alert; after it: alert again.
        assert_eq!(avail(&mut t, 6000, 10_000), (Level::Low, false));
        assert_eq!(avail(&mut t, 6400, 12_000).0, Level::Tight);
        assert_eq!(avail(&mut t, 6000, 2_000 + ALERT_COOLDOWN_MS).1, true);
    }

    #[test]
    fn threads_are_not_counted_as_processes() {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                })
            })
            .collect();
        let sys = refreshed();
        let me = Pid::from_u32(std::process::id());
        let pids = tree_pids(&sys, &children_map(&sys), me);
        assert!(pids.iter().all(|p| sys.process(*p).unwrap().thread_kind().is_none()));
        // Other tests may have child processes of their own, so compare with the sum over
        // the distinct processes found rather than with this process alone.
        let expected: u64 = pids.iter().map(|p| sys.process(*p).unwrap().memory()).sum();
        assert_eq!(tree_rss(&sys, std::process::id()), expected, "RSS counted once, not per thread");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for t in threads {
            t.join().unwrap();
        }
    }

    #[test]
    fn reused_or_dead_pid_is_dropped_from_cache() {
        let sys = refreshed();
        let me = std::process::id();
        let mut c = ShellPids::default();
        c.record("s", "p1", Some(me), 0);
        c.record("s", "p2", Some(4_000_000_000), 0);
        c.validate(&sys);
        assert!(!c.needs_lookup("s", "p1", 0), "alive pid kept, start time recorded");
        assert!(c.needs_lookup("s", "p2", 0), "missing process dropped");
        if let Some(Lookup::Found(_, start)) = c.0.get_mut(&("s".to_string(), "p1".to_string())) {
            *start = Some(1);
        }
        c.validate(&sys);
        assert!(c.needs_lookup("s", "p1", 0), "different start time means a new process");
    }

    #[tokio::test(start_paused = true)]
    async fn slow_lookups_are_capped_and_do_not_block() {
        let needed = vec![
            ("s".to_string(), PathBuf::from("/x"), "fast".to_string()),
            ("s".to_string(), PathBuf::from("/x"), "slow".to_string()),
        ];
        let start = tokio::time::Instant::now();
        let out = run_lookups(
            needed,
            |_, pane| async move {
                if pane == "slow" {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                }
                Some(5)
            },
            LOOKUP_ROUND_CAP,
        )
        .await;
        assert_eq!(
            out,
            vec![
                ("s".to_string(), "fast".to_string(), Some(5)),
                ("s".to_string(), "slow".to_string(), None),
            ]
        );
        assert!(start.elapsed() <= LOOKUP_ROUND_CAP);
    }

    #[test]
    fn dropped_lookup_is_recorded_failed_and_not_retried_at_once() {
        let mut c = ShellPids::default();
        c.record("s", "slow", None, 1_000);
        assert!(!c.needs_lookup("s", "slow", 2_000));
        assert!(c.needs_lookup("s", "slow", 1_000 + RETRY_LOOKUP_MS));
    }

    #[test]
    fn process_scan_only_when_looked_at_or_every_15_s() {
        assert!(!scan_due(false, true, None, 0), "no panes: never");
        assert!(scan_due(true, false, None, 0), "first sample with panes");
        assert!(!scan_due(true, false, Some(1_000), 15_999));
        assert!(scan_due(true, false, Some(1_000), 16_000));
        assert!(scan_due(true, true, Some(1_000), 3_000), "panel or tooltip open: every sample");
        let ui = UiActivity::default();
        assert!(!ui.wants_detail());
        ui.set_detail(UiDetail::QueuePanel, true);
        ui.set_detail(UiDetail::MemoryTip, true);
        ui.set_detail(UiDetail::QueuePanel, false);
        assert!(ui.wants_detail(), "tooltip still open");
        ui.set_visible(false);
        assert!(!ui.wants_detail(), "hidden window shows nothing");
        ui.set_visible(true);
        ui.set_detail(UiDetail::MemoryTip, false);
        assert!(!ui.wants_detail());
    }

    #[test]
    fn hidden_window_gets_samples_only_on_real_change() {
        let s = |avail: u64, level: Level| Sample { at_ms: 1, avail_mb: avail, level, ..Default::default() };
        assert!(emit_due(true, Some((9000, Level::Ok)), &s(9000, Level::Ok)), "visible: always");
        assert!(emit_due(false, None, &s(9000, Level::Ok)), "first one");
        assert!(!emit_due(false, Some((9000, Level::Ok)), &s(9064, Level::Ok)));
        assert!(!emit_due(false, Some((9000, Level::Ok)), &s(8936, Level::Ok)));
        assert!(emit_due(false, Some((9000, Level::Ok)), &s(9065, Level::Ok)));
        assert!(emit_due(false, Some((9000, Level::Ok)), &s(8935, Level::Ok)));
        assert!(emit_due(false, Some((8200, Level::Ok)), &s(8190, Level::Tight)), "level change");
    }

    #[test]
    fn not_ready_until_first_sample() {
        assert!(!MemoryStatus::default().is_ready());
    }

    #[test]
    fn status_wire_format() {
        let st = MemoryStatus { sample: Sample { level: Level::Low, ..Default::default() }, history: vec![(1, 2)] };
        let v = serde_json::to_value(&st).unwrap();
        assert_eq!(v["sample"]["level"], "LOW");
        assert_eq!(v["sample"]["availMb"], 0);
        assert_eq!(v["history"][0], json!([1, 2]));
    }
}
