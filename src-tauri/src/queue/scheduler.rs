//! Runs the queue inside the GUI. Event driven: one step on every memory sample, pane
//! status change, queue change and finished wait or launch; there is no polling loop of its
//! own. The oldest queued task waits in the `GateService` (rules `Need::QueueTask`, the
//! "Batas tercapai" dialog); a grant launches it. Launches never exceed what the gate grants
//! and are never retried automatically.

use super::launch::{BoxFuture, HerdrApi, LaunchFailure, PROMPT_BUDGET, START_BUDGET, launch_in};
use super::model::{QueueFile, QueuedTask, TaskSpec, TaskState, validate_spec};
use super::{QUEUE_FILE, add_task, cancel_task, io_err};
use crate::app::{Emitter, Registry};
use crate::control::ReplySink;
use crate::datafile::{self, Stamp, read_json, update_json_with};
use crate::gate::lease::{LeaseHolder, PENDING_PREFIX};
use crate::gate::lease_ops::MAX_LEASE_WAIT_S;
use crate::gate::{GateName, GateService, Need, Outcome, gate_level, gb};
use crate::inbox::{EntryKind, InboxSink, NewEntry};
use crate::memory::{Level, MemoryNotifier, Sample};
use crate::model::{AgentStatus, SessionView};
use crate::studio::layer::config_dir_for;
use crate::studio::personas::{agent_name, persona};
use crate::studio::settings::TOTAL_GATE;
use crate::studio::state::StudioSettings;
use crate::team::launch::ensure_installed;
use chrono::Local;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

pub const EV_QUEUE: &str = "queue-changed";
/// A launch (space, agent, prompt) is bounded by this (`START_BUDGET + PROMPT_BUDGET`).
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);
pub const LOST_MESSAGE: &str = "hilang setelah restart";
pub const STUCK_MESSAGE: &str = "peluncuran macet lebih dari 60 detik";
/// Two quiet readings count only when taken at least this far apart.
const QUIET_SPACING: Duration = Duration::from_secs(5);
/// One unthrottled look at the session this long after a launch.
const EARLY_LOOK: Duration = Duration::from_secs(5);
const _: () = assert!(START_BUDGET.as_secs() + PROMPT_BUDGET.as_secs() == LAUNCH_TIMEOUT.as_secs());
/// Sessions that are not attached are read with `session.snapshot` at most this often.
const SNAPSHOT_EVERY: Duration = Duration::from_secs(15);
/// A pane missing from the view right after launch may just not be in it yet.
const GONE_GRACE: Duration = Duration::from_secs(30);
/// After the gate turned a wait down (too many waiters), the next try waits this long.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// Pane ids with their agent status.
pub type PaneList = Vec<(String, AgentStatus)>;

/// Pane status of attached sessions (the registry's last views).
pub trait PaneSource: Send + Sync {
    /// `None` when the session is not attached.
    fn panes(&self, session: &str) -> Option<Vec<(String, AgentStatus)>>;
    /// Changes whenever an attached session's panes change.
    fn changes(&self) -> watch::Receiver<u64>;
}

impl PaneSource for Registry {
    fn panes(&self, session: &str) -> Option<Vec<(String, AgentStatus)>> {
        self.panes_of(session)
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.subscribe_panes()
    }
}

impl HerdrApi for Registry {
    fn call<'a>(&'a self, session: &'a str, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(self.api_call(session, method, params))
    }
}

/// What the panel shows: the tasks, the pause flag and whether `queue.json` is corrupt.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct QueueView {
    pub tasks: Vec<QueuedTask>,
    pub paused: bool,
    pub corrupt: bool,
}

pub const CORRUPT_TITLE: &str = "File antrian rusak — antrian dijeda";

/// The GUI's copy of `queue.json`: re-read only when the file's stamp (mtime, size) changed,
/// i.e. when someone else (CLI, MCP without the GUI) wrote it.
#[derive(Default)]
struct Cache {
    loaded: bool,
    stamp: Option<Stamp>,
    /// Last good content. While the file is corrupt it stays, paused.
    file: QueueFile,
    corrupt: bool,
}

/// The queue file inside the GUI: every change emits `queue-changed` and wakes the scheduler.
pub struct QueueService {
    path: PathBuf,
    emitter: Arc<dyn Emitter>,
    wake: Notify,
    cache: Mutex<Cache>,
    alert: Mutex<Option<Arc<dyn MemoryNotifier>>>,
    inbox: Mutex<Option<Arc<dyn InboxSink>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl QueueService {
    pub fn new(data_dir: &Path, emitter: Arc<dyn Emitter>) -> Arc<Self> {
        Arc::new(Self {
            path: data_dir.join(QUEUE_FILE),
            emitter,
            wake: Notify::new(),
            cache: Mutex::default(),
            alert: Mutex::new(None),
            inbox: Mutex::new(None),
        })
    }

    /// Desktop notification when `queue.json` turns out corrupt.
    pub fn set_alert(&self, n: Arc<dyn MemoryNotifier>) {
        *lock(&self.alert) = Some(n);
    }

    /// Finished tasks are filed in the notification inbox (no desktop popup).
    pub fn set_inbox(&self, sink: Arc<dyn InboxSink>) {
        *lock(&self.inbox) = Some(sink);
    }

    // Sync write on purpose: `update` right above does the same file IO on this task.
    fn record_done(&self, title: &str, session: &str) {
        if let Some(sink) = lock(&self.inbox).clone() {
            sink.record(NewEntry {
                kind: EntryKind::QueueDone,
                title: "Task antrian selesai".into(),
                body: title.into(),
                place: Some(session.into()),
                target: None,
            });
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The queue as the GUI knows it. Reads the file only when it changed on disk. A corrupt
    /// file is never read as empty: the last good content stays, paused, and the user is told
    /// once; the next write sets the corrupt file aside and writes that content back.
    pub fn view(&self) -> QueueView {
        let now = datafile::stamp(&self.path);
        let mut c = lock(&self.cache);
        if c.loaded && now == c.stamp {
            return QueueView { tasks: c.file.tasks.clone(), paused: c.file.paused, corrupt: c.corrupt };
        }
        let mut became_corrupt = false;
        match read_json::<QueueFile>(&self.path) {
            Ok(f) => {
                c.file = f;
                c.corrupt = false;
                c.stamp = now;
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                became_corrupt = !c.corrupt;
                c.corrupt = true;
                c.file.paused = true;
                c.stamp = now;
                eprintln!("antrian: {}: {e}", self.path.display());
            }
            // Unreadable for now (permissions, I/O): keep what we had, try again next time.
            Err(e) => eprintln!("antrian: {}", io_err(e)),
        }
        c.loaded = true;
        let v = QueueView { tasks: c.file.tasks.clone(), paused: c.file.paused, corrupt: c.corrupt };
        drop(c);
        if became_corrupt {
            if let Some(n) = lock(&self.alert).clone() {
                n.alert(CORRUPT_TITLE, "queue.json tidak bisa dibaca. Data terakhir tetap dipakai; lanjutkan antrian untuk menulisnya ulang.");
            }
            self.emitter.emit(EV_QUEUE, json!(v));
        }
        v
    }

    /// The queue content as the GUI knows it (see `view`).
    pub fn snapshot(&self) -> QueueFile {
        let v = self.view();
        QueueFile { tasks: v.tasks, paused: v.paused, ..Default::default() }
    }

    pub fn list(&self) -> Result<QueueFile, String> {
        Ok(self.snapshot())
    }

    fn changed(&self) {
        self.emitter.emit(EV_QUEUE, json!(self.view()));
        self.wake.notify_one();
    }

    /// Changes the file under its lock. A corrupt file is replaced by the last good content
    /// (kept paused) before `f` runs; the cache takes the written content without a re-read.
    pub fn update<R>(&self, f: impl FnOnce(&mut QueueFile) -> R) -> io::Result<R> {
        if !lock(&self.cache).loaded {
            self.view();
        }
        let good = {
            let c = lock(&self.cache);
            QueueFile { tasks: c.file.tasks.clone(), paused: true, ..Default::default() }
        };
        let mut written = None;
        let (r, stamp) = update_json_with(&self.path, || Some(good), |q: &mut QueueFile| {
            let r = f(q);
            written = Some(q.clone());
            r
        })?;
        if let Some(file) = written {
            let mut c = lock(&self.cache);
            *c = Cache { loaded: true, stamp, file, corrupt: false };
        }
        self.changed();
        Ok(r)
    }

    pub fn add(&self, spec: TaskSpec) -> Result<(QueuedTask, usize), String> {
        let spec = validate_spec(spec)?;
        self.update(|f| add_task(f, spec, Local::now())).map_err(io_err)?
    }

    pub fn cancel(&self, id: &str) -> Result<(), String> {
        self.update(|f| cancel_task(f, id, Local::now())).map_err(io_err)?
    }

    /// Pause or resume; resuming is always the user's decision.
    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.update(|f| f.paused = paused).map_err(io_err)
    }
}

enum Event {
    Granted(String),
    /// The wait ended without a grant (cancelled, or the gate turned it down).
    WaitEnded { id: String, denied: bool },
    /// The space exists: its ids are saved before the agent is started.
    Created { id: String, ws: String, pane: String },
    Launched(String, Result<(String, String), LaunchFailure>),
    /// Look at `session` again now, not after the throttle.
    Refresh(String),
}

struct Waiting {
    task_id: String,
    /// Dropping it (or sending true) ends the wait in the gate.
    _cancel: watch::Sender<bool>,
}

#[derive(Default)]
struct LoopState {
    waiting: Option<Waiting>,
    launching: HashSet<String>,
    critical_latched: bool,
    retry_at: Option<Instant>,
    snapshots: HashMap<String, (Instant, Option<PaneList>)>,
    /// When this run first saw a task `Active` (idle after a full interval means done).
    active_since: HashMap<String, Instant>,
    /// Per task: fresh quiet readings in a row (idle, done or no agent) and when the last
    /// one was taken.
    quiet: HashMap<String, (u8, Instant)>,
}

/// Holds a persona task's assistant slots until its pane exists.
fn pending_holder(session: &str, id: &str) -> LeaseHolder {
    LeaseHolder { session: session.to_string(), pane: format!("{PENDING_PREFIX}queue-{id}") }
}

fn persona_field(spec: &TaskSpec) -> Option<&'static str> {
    spec.persona.as_deref().and_then(persona).and_then(|d| d.field)
}

/// True when the waiter was cancelled (its sink closed).
async fn cancelled(out: &ReplySink) -> bool {
    tokio::time::timeout(Duration::ZERO, out.closed()).await.is_ok()
}

/// Takes `assistant:<field>`, then `assistant:total`, for `holder`. `lease_slot` waits at
/// most `MAX_LEASE_WAIT_S`; a wait that ran out is asked again until it is granted or the
/// task is cancelled. `Err(denied)` when it ended without both slots.
async fn take_assistant_slots(gate: &Arc<GateService>, field: &str, holder: &LeaseHolder, out: &ReplySink) -> Result<(), bool> {
    for name in [GateName::assistant(field), GateName::parse(TOTAL_GATE)] {
        let name = name.map_err(|_| true)?;
        loop {
            let began = Instant::now();
            match gate.lease_slot(name.clone(), None, holder.clone(), MAX_LEASE_WAIT_S, out).await {
                Ok(_) => break,
                Err(_) if cancelled(out).await => return Err(false),
                // The wait timed out (the cap), so ask again; anything sooner is a refusal.
                Err(_) if began.elapsed() + Duration::from_secs(1) >= Duration::from_secs(MAX_LEASE_WAIT_S) => {}
                Err(_) => return Err(true),
            }
        }
    }
    Ok(())
}

/// Counts a quiet reading (idle, done, or no agent) of an active task. A slot is freed only
/// for an agent that was confirmed ready or seen working, and only after two consecutive
/// readings taken at least 15 s after the task became active. Stale (cached) readings and
/// the same reading seen twice do not count. True when the task is finished.
fn quiet_reading(st: &mut LoopState, id: &str, read_at: Instant, since: Instant, eligible: bool) -> bool {
    if !eligible || read_at.saturating_duration_since(since) < SNAPSHOT_EVERY {
        return false;
    }
    let e = st.quiet.entry(id.to_string()).or_insert((0, since));
    // The second reading must be a separate look, not the same moment seen twice.
    if e.0 == 0 || read_at.saturating_duration_since(e.1) >= QUIET_SPACING {
        e.0 = e.0.saturating_add(1);
        e.1 = read_at;
    }
    e.0 >= 2
}

pub struct Scheduler {
    pub svc: Arc<QueueService>,
    pub gate: Arc<GateService>,
    pub api: Arc<dyn HerdrApi>,
    pub panes: Arc<dyn PaneSource>,
    pub notifier: Arc<dyn MemoryNotifier>,
    pub sample: watch::Receiver<Sample>,
    /// Where a persona task's `CLAUDE_CONFIG_DIR` comes from (the project's config dir).
    pub studio: Arc<StudioSettings>,
}

fn snapshot_panes(session: &str, v: &Value) -> Option<Vec<(String, AgentStatus)>> {
    let view = SessionView::from_snapshot(session, v.get("snapshot").unwrap_or(v)).ok()?;
    Some(view.panes.into_iter().map(|p| (p.id, p.agent_status)).collect())
}

impl Scheduler {
    pub fn spawn(self) -> JoinHandle<()> {
        tokio::spawn(self.run())
    }

    async fn run(self) {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut st = LoopState::default();
        self.reconcile_after_restart().await;
        let mut samples = self.sample.clone();
        let mut panes = self.panes.changes();
        let mut panes_alive = true;
        loop {
            self.step(&mut st, &tx).await;
            tokio::select! {
                r = samples.changed() => if r.is_err() { return },
                r = panes.changed(), if panes_alive => if r.is_err() { panes_alive = false },
                _ = self.svc.wake.notified() => {}
                Some(ev) = rx.recv() => self.on_event(ev, &mut st, &tx).await,
            }
        }
    }

    /// Tasks that were starting or running when the app quit: still there in herdr →
    /// `Active`, otherwise `Failed`. Nothing is relaunched.
    async fn reconcile_after_restart(&self) {
        let file = self.svc.snapshot();
        // The launch gap also covers a launch made just before the restart.
        if let Some(last) = file.tasks.iter().filter_map(|t| t.launched).max() {
            let ago = u64::try_from((Local::now() - last).num_milliseconds()).unwrap_or(0);
            let at = self.gate.now_ms().saturating_sub(ago);
            self.gate.update_state(|g| g.last_launch_ms = Some(g.last_launch_ms.map_or(at, |x| x.max(at))));
        }
        let mut verdicts = Vec::new();
        for t in file.tasks.iter().filter(|t| t.state.is_running()) {
            // Only a pane missing from a successful snapshot counts as gone; an error keeps
            // the task (and its slot) and it is looked at again later.
            let alive = match &t.pane_id {
                Some(p) => match self.api.call(&t.spec.session, "session.snapshot", json!({})).await {
                    Ok(v) => match snapshot_panes(&t.spec.session, &v) {
                        Some(l) => l.iter().any(|(id, _)| id == p),
                        None => true,
                    },
                    Err(_) => true,
                },
                None => false,
            };
            verdicts.push((t.id.clone(), alive));
        }
        if verdicts.is_empty() {
            return;
        }
        let _ = self.svc.update(|f| {
            for (id, alive) in verdicts {
                let Some(t) = f.get_mut(&id) else { continue };
                if !t.state.is_running() {
                    continue;
                }
                if alive {
                    t.state = TaskState::Active;
                } else {
                    t.state = TaskState::Failed { message: LOST_MESSAGE.into() };
                    t.finished = Some(Local::now());
                }
            }
        });
    }

    async fn step(&self, st: &mut LoopState, tx: &mpsc::UnboundedSender<Event>) {
        let mut file = self.svc.snapshot();
        self.check_critical(st, &mut file);
        if self.track_running(st, &file).await {
            file = self.svc.snapshot();
        }
        let running = u8::try_from(file.running()).unwrap_or(u8::MAX);
        let g = self.gate.state();
        if g.queue_active != running || g.paused != file.paused {
            let paused = file.paused;
            self.gate.update_state(|g| {
                g.queue_active = running;
                g.paused = paused;
            });
        }
        let head = if file.paused { None } else { file.head().cloned() };
        if st.waiting.as_ref().is_some_and(|w| head.as_ref().map(|h| &h.id) != Some(&w.task_id)) {
            st.waiting = None;
        }
        let Some(head) = head else { return };
        if st.waiting.is_some() || st.retry_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        st.retry_at = None;
        let session = head.spec.session.clone();
        if self.api.call(&session, "ping", json!({})).await.is_err() {
            self.fail_queued(&head.id, format!("session {session} tidak jalan"));
            return;
        }
        // Before any slot is taken: a field with no assistants allowed never waits.
        if let Some(field) = persona_field(&head.spec)
            && GateName::assistant(field).is_ok_and(|g| self.gate.limits().slots_for(&g) == 0)
        {
            self.fail_queued(&head.id, format!("Asisten bidang {field} dimatikan (batas 0)"));
            return;
        }
        // Before any slot is taken: a persona that is not installed fails the task now.
        if let Err(e) = self.persona_dir(&head.spec) {
            self.fail_queued(&head.id, e);
            return;
        }
        st.waiting = Some(self.spawn_wait(&head, tx));
    }

    /// `CLAUDE_CONFIG_DIR` of a persona task: the project's config dir (`None`: the default
    /// one, nothing to set). Fails when the persona is not installed there.
    fn persona_dir(&self, spec: &TaskSpec) -> Result<Option<String>, String> {
        let Some(p) = &spec.persona else { return Ok(None) };
        let project = config_dir_for(Path::new(&spec.cwd), &self.studio.get());
        if let Some(dir) = project.clone().or_else(|| dirs::home_dir().map(|h| h.join(".claude"))) {
            ensure_installed(&dir, p)?;
        }
        Ok(project.map(|d| d.to_string_lossy().into_owned()))
    }

    /// Gives back the assistant slots of a persona task: those still on its pending holder
    /// and those moved to its pane.
    fn release_slots(&self, t: &QueuedTask) {
        if t.spec.persona.is_none() {
            return;
        }
        self.gate.release_holder(&pending_holder(&t.spec.session, &t.id), true);
        if let Some(p) = &t.pane_id {
            self.gate.release_holder(&LeaseHolder { session: t.spec.session.clone(), pane: p.clone() }, true);
        }
    }

    fn task(&self, id: &str) -> Option<QueuedTask> {
        self.svc.snapshot().tasks.into_iter().find(|t| t.id == id)
    }

    /// CRITICAL pauses the queue once per CRITICAL episode, with a notification. Resuming
    /// is left to the user.
    fn check_critical(&self, st: &mut LoopState, file: &mut QueueFile) {
        let s = self.sample.borrow().clone();
        if s.at_ms == 0 {
            return;
        }
        let critical = gate_level(&s, &self.gate.limits()) == Level::Critical;
        if !critical {
            st.critical_latched = false;
            return;
        }
        if st.critical_latched {
            return;
        }
        st.critical_latched = true;
        if file.paused {
            return;
        }
        match self.svc.set_paused(true) {
            Ok(()) => {
                file.paused = true;
                self.notifier.alert(
                    "Antrian dijeda",
                    &format!("Memori kritis ({} tersisa). Lanjutkan antrian secara manual.", gb(s.avail_mb)),
                );
            }
            Err(e) => eprintln!("antrian: {e}"),
        }
    }

    /// Panes of `session`: the attached view, else a throttled `session.snapshot`.
    /// Panes of `session` and when they were read: the attached view (current), else a
    /// `session.snapshot` taken at most every 15 s. `None` when no reading succeeded.
    async fn panes_of(&self, st: &mut LoopState, session: &str) -> Option<(Instant, PaneList)> {
        if let Some(p) = self.panes.panes(session) {
            return Some((Instant::now(), p));
        }
        if let Some((at, cached)) = st.snapshots.get(session)
            && at.elapsed() < SNAPSHOT_EVERY
        {
            return cached.clone().map(|l| (*at, l));
        }
        let taken = Instant::now();
        let fresh = match self.api.call(session, "session.snapshot", json!({})).await {
            Ok(v) => snapshot_panes(session, &v),
            Err(_) => None,
        };
        st.snapshots.insert(session.to_string(), (taken, fresh.clone()));
        fresh.map(|l| (taken, l))
    }

    /// Updates active tasks from their pane status and fails launches that got stuck.
    /// True when the file changed.
    async fn track_running(&self, st: &mut LoopState, file: &QueueFile) -> bool {
        let now = Local::now();
        let mut changes: Vec<QueuedTask> = Vec::new();
        for t in &file.tasks {
            match &t.state {
                TaskState::Active => {
                    let Some(pane) = t.pane_id.clone() else { continue };
                    let since = *st.active_since.entry(t.id.clone()).or_insert_with(Instant::now);
                    let Some((read_at, list)) = self.panes_of(st, &t.spec.session).await else { continue };
                    let mut next = t.clone();
                    match list.iter().find(|(id, _)| *id == pane) {
                        Some((_, status)) => {
                            if matches!(status, AgentStatus::Working | AgentStatus::Blocked) {
                                next.seen_working = true;
                                st.quiet.remove(&t.id);
                            } else if quiet_reading(st, &t.id, read_at, since, t.agent_ready || next.seen_working) {
                                next.state = TaskState::Done;
                                next.finished = Some(now);
                            }
                        }
                        // Only a successful reading taken after the grace proves the pane is gone.
                        None if read_at.saturating_duration_since(since) > GONE_GRACE => {
                            next.state = if t.seen_working || t.agent_ready {
                                TaskState::Done
                            } else {
                                TaskState::Failed { message: "pane ditutup".into() }
                            };
                            next.finished = Some(now);
                        }
                        None => {}
                    }
                    if next.state.is_finished() {
                        st.active_since.remove(&t.id);
                        st.quiet.remove(&t.id);
                    }
                    if next != *t {
                        changes.push(next);
                    }
                }
                // Not launching in this run (should not happen) and too old: never stuck forever.
                TaskState::Launching
                    if !st.launching.contains(&t.id)
                        && t.launched.is_none_or(|l| now - l > chrono::TimeDelta::seconds(120)) =>
                {
                    let mut next = t.clone();
                    next.state = TaskState::Failed { message: STUCK_MESSAGE.into() };
                    next.finished = Some(now);
                    changes.push(next);
                }
                _ => {}
            }
        }
        if changes.is_empty() {
            return false;
        }
        let r = self.svc.update(|f| {
            let mut done = Vec::new();
            let mut ended = Vec::new();
            for c in changes {
                if let Some(t) = f.get_mut(&c.id)
                    && t.state.is_running()
                {
                    if c.state == TaskState::Done {
                        done.push((c.spec.title.clone(), c.spec.session.clone()));
                    }
                    if c.state.is_finished() {
                        ended.push(c.clone());
                    }
                    *t = c;
                }
            }
            (done, ended)
        });
        match r {
            Ok((done, ended)) => {
                for t in &ended {
                    self.release_slots(t);
                }
                for (title, session) in done {
                    self.svc.record_done(&title, &session);
                }
            }
            Err(e) => eprintln!("antrian: {e}"),
        }
        true
    }

    fn fail_queued(&self, id: &str, message: String) {
        let r = self.svc.update(|f| {
            if let Some(t) = f.get_mut(id)
                && t.state == TaskState::Queued
            {
                t.state = TaskState::Failed { message: message.clone() };
                t.finished = Some(Local::now());
            }
        });
        if let Err(e) = r {
            eprintln!("antrian: {e}");
        }
    }

    fn spawn_wait(&self, head: &QueuedTask, tx: &mpsc::UnboundedSender<Event>) -> Waiting {
        let (out, mut replies, cancel) = ReplySink::detached(0);
        let gate = self.gate.clone();
        let tx = tx.clone();
        let id = head.id.clone();
        let label = head.spec.title.clone();
        // A persona task takes its assistant slots before it queues for the launch: a full
        // field holds up everything behind it (head-of-line), plain tasks included.
        let slots = persona_field(&head.spec).map(|f| (f, pending_holder(&head.spec.session, &head.id)));
        tokio::spawn(async move {
            // `Waiting` lines are for socket clients; the dialog speaks for this waiter.
            let drain = tokio::spawn(async move { while replies.recv().await.is_some() {} });
            let held = match &slots {
                Some((field, holder)) => take_assistant_slots(&gate, field, holder, &out).await,
                None => Ok(()),
            };
            let outcome = match held {
                Ok(()) => gate.wait(Need::QueueTask, label, &out, None).await,
                Err(false) => Outcome::Closed,
                Err(true) => Outcome::Denied("slot asisten tidak didapat".into()),
            };
            drain.abort();
            let ev = match outcome {
                // The queue's own counters hold the slot, not the guard.
                Outcome::Granted(_) => Event::Granted(id),
                other => {
                    // The task launches no more: its slots (if any) go back.
                    if let Some((_, holder)) = &slots {
                        gate.release_holder(holder, true);
                    }
                    Event::WaitEnded { id, denied: !matches!(other, Outcome::Closed) }
                }
            };
            let _ = tx.send(ev);
        });
        Waiting { task_id: head.id.clone(), _cancel: cancel }
    }

    async fn on_event(&self, ev: Event, st: &mut LoopState, tx: &mpsc::UnboundedSender<Event>) {
        match ev {
            Event::WaitEnded { id, denied } => {
                if st.waiting.as_ref().is_some_and(|w| w.task_id == id) {
                    st.waiting = None;
                }
                if denied {
                    st.retry_at = Some(Instant::now() + RETRY_AFTER);
                }
            }
            Event::Granted(id) => {
                if st.waiting.as_ref().is_some_and(|w| w.task_id == id) {
                    st.waiting = None;
                }
                let launched_ms = self.gate.now_ms();
                let queued = self.task(&id);
                // A persona that went missing since the wait began: the task fails, slots go back.
                let dir = match queued.as_ref().map(|t| self.persona_dir(&t.spec)) {
                    Some(Err(e)) => {
                        self.release_slots(queued.as_ref().expect("checked above"));
                        self.fail_queued(&id, e);
                        return;
                    }
                    Some(Ok(d)) => d,
                    None => None,
                };
                let task = self.svc.update(|f| {
                    let t = f.get_mut(&id)?;
                    if t.state != TaskState::Queued {
                        return None;
                    }
                    t.state = TaskState::Launching;
                    t.launched = Some(Local::now());
                    Some(t.clone())
                });
                let task = match task {
                    Ok(Some(t)) => t,
                    Ok(None) => {
                        // Cancelled between the grant and now.
                        if let Some(t) = &queued {
                            self.release_slots(t);
                        }
                        return;
                    }
                    Err(e) => {
                        // Not recorded, so not launched; wait before the gate is asked again.
                        eprintln!("antrian: {e}");
                        if let Some(t) = &queued {
                            self.release_slots(t);
                        }
                        st.retry_at = Some(Instant::now() + RETRY_AFTER);
                        return;
                    }
                };
                // Counted at once, so the next waiter sees the gap and the active count.
                self.gate.update_state(|g| {
                    g.last_launch_ms = Some(launched_ms);
                    g.queue_active = g.queue_active.saturating_add(1);
                });
                st.launching.insert(id.clone());
                let api = self.api.clone();
                let tx = tx.clone();
                let mut spec = task.spec.clone();
                if let Some(p) = &spec.persona {
                    spec.args = vec!["--agent".into(), agent_name(p)];
                }
                tokio::spawn(async move {
                    let created_tx = tx.clone();
                    let tid = id.clone();
                    let on_created = move |ws: &str, pane: &str| {
                        let _ = created_tx.send(Event::Created { id: tid.clone(), ws: ws.into(), pane: pane.into() });
                    };
                    // `launch` bounds itself; this outer limit is only a backstop.
                    let r = tokio::time::timeout(
                        LAUNCH_TIMEOUT + Duration::from_secs(5),
                        launch_in(&*api, &task.id, &spec, dir.as_deref(), &on_created),
                    )
                    .await
                    .unwrap_or_else(|_| {
                        // Unknown how far it got: count it as started so its slot stays held.
                        Err(LaunchFailure { message: STUCK_MESSAGE.into(), ids: None, agent_started: true })
                    });
                    let _ = tx.send(Event::Launched(id, r));
                });
            }
            Event::Created { id, ws, pane } => {
                // The slots a persona task took move from the pending holder to its pane.
                if let Some(t) = self.task(&id).filter(|t| t.spec.persona.is_some()) {
                    let from = pending_holder(&t.spec.session, &id);
                    let to = LeaseHolder { session: t.spec.session.clone(), pane: pane.clone() };
                    for l in self.gate.holder_leases(&from) {
                        if let Err(e) = self.gate.reassign_lease(&l.id, &from, to.clone()) {
                            eprintln!("antrian: {e}");
                        }
                    }
                }
                let r = self.svc.update(|f| {
                    if let Some(t) = f.get_mut(&id)
                        && t.state == TaskState::Launching
                    {
                        t.workspace_id = Some(ws);
                        t.pane_id = Some(pane);
                    }
                });
                if let Err(e) = r {
                    eprintln!("antrian: {e}");
                }
            }
            Event::Refresh(session) => {
                st.snapshots.remove(&session);
            }
            Event::Launched(id, r) => {
                st.launching.remove(&id);
                let problem = r.as_ref().err().map(|e| e.message.clone());
                let runs = match &r {
                    Ok(_) => true,
                    Err(e) => e.agent_started,
                };
                // No agent in the pane: a persona task's slots go back now.
                if !runs && let Some(t) = self.task(&id) {
                    self.release_slots(&t);
                    if let Some((_, pane)) = r.as_ref().err().and_then(|e| e.ids.clone()) {
                        self.gate.release_holder(&LeaseHolder { session: t.spec.session.clone(), pane }, true);
                    }
                }
                let done = self.svc.update(|f| {
                    let t = f.get_mut(&id)?;
                    if t.state != TaskState::Launching {
                        return None;
                    }
                    match r {
                        Ok((ws, pane)) => {
                            t.state = TaskState::Active;
                            t.workspace_id = Some(ws);
                            t.pane_id = Some(pane);
                            t.seen_working = false;
                            t.agent_ready = true;
                        }
                        Err(e) => {
                            if let Some((ws, pane)) = e.ids {
                                t.workspace_id = Some(ws);
                                t.pane_id = Some(pane);
                            }
                            if e.agent_started {
                                // The agent may run in its pane: keep the slot until it is done
                                // or its pane is gone.
                                t.state = TaskState::Active;
                                t.message = Some(e.message);
                            } else {
                                t.state = TaskState::Failed { message: e.message };
                                t.finished = Some(Local::now());
                            }
                        }
                    }
                    Some((t.spec.title.clone(), t.spec.session.clone()))
                });
                let Ok(Some((title, session))) = done else { return };
                if runs {
                    st.active_since.insert(id.clone(), Instant::now());
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(EARLY_LOOK).await;
                        let _ = tx.send(Event::Refresh(session));
                    });
                }
                if let Some(e) = problem {
                    self.notifier.alert_kind(EntryKind::QueueFailed, "Task antrian gagal", &format!("{title}: {e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Limits;
    use crate::queue::launch::tests::FakeApi;
    use crate::reminders::scheduler::NullEmitter;
    use std::sync::Mutex;

    thread_local! {
        static BASE: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    }

    /// Milliseconds on tokio's (paused) clock, per test thread.
    fn tokio_ms() -> u64 {
        BASE.with(|b| {
            let base = b.get().unwrap_or_else(|| {
                let now = Instant::now();
                b.set(Some(now));
                now
            });
            1_000_000 + base.elapsed().as_millis() as u64
        })
    }

    #[derive(Default)]
    struct Sink(Mutex<Vec<NewEntry>>);
    impl InboxSink for Sink {
        fn record(&self, e: NewEntry) {
            self.0.lock().unwrap().push(e);
        }
    }

    #[derive(Default)]
    struct Alerts(Mutex<Vec<(String, String)>>);
    impl MemoryNotifier for Alerts {
        fn alert(&self, title: &str, body: &str) {
            self.0.lock().unwrap().push((title.into(), body.into()));
        }
    }

    struct FakePanes {
        attached: Mutex<HashMap<String, Vec<(String, AgentStatus)>>>,
        tx: watch::Sender<u64>,
    }
    impl FakePanes {
        fn new() -> Self {
            Self { attached: Mutex::default(), tx: watch::Sender::new(0) }
        }
        fn set(&self, session: &str, panes: &[(&str, AgentStatus)]) {
            self.attached
                .lock()
                .unwrap()
                .insert(session.into(), panes.iter().map(|(p, s)| (p.to_string(), *s)).collect());
            self.tx.send_modify(|n| *n += 1);
        }
    }
    impl PaneSource for FakePanes {
        fn panes(&self, session: &str) -> Option<Vec<(String, AgentStatus)>> {
            self.attached.lock().unwrap().get(session).cloned()
        }
        fn changes(&self) -> watch::Receiver<u64> {
            self.tx.subscribe()
        }
    }

    fn sample(avail: u64) -> Sample {
        Sample { at_ms: tokio_ms(), avail_mb: avail, total_mb: 32768, swap_free_mb: 0, ..Sample::default() }
    }

    struct Fx {
        studio: Arc<StudioSettings>,
        /// A git folder whose project config dir has the assistant personas installed.
        repo: tempfile::TempDir,
        _cfg: tempfile::TempDir,
        _studio_dir: tempfile::TempDir,
        svc: Arc<QueueService>,
        gate: Arc<GateService>,
        api: Arc<FakeApi>,
        panes: Arc<FakePanes>,
        alerts: Arc<Alerts>,
        tx: watch::Sender<Sample>,
        dir: tempfile::TempDir,
        _watch: JoinHandle<()>,
    }

    fn fx(avail: u64) -> Fx {
        fx_with(avail, Limits::default())
    }

    fn fx_with(avail: u64, limits: Limits) -> Fx {
        tokio_ms();
        let dir = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        let cfg = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(cfg.path().join("agents")).unwrap();
        let fe = crate::studio::personas::persona("fe-assistant").unwrap();
        std::fs::write(cfg.path().join("agents/studio-fe-assistant.md"), crate::studio::personas::render_agent_file(fe, "inherit")).unwrap();
        // Its own folder: saving mirrors assistant limits into `limits.json`, which the gate reads.
        let studio_dir = tempfile::tempdir().unwrap();
        let studio = StudioSettings::new(studio_dir.path().to_path_buf(), None);
        let mut s = studio.get();
        s.project_config_dirs.insert(
            crate::studio::layer::repo_key(repo.path()).unwrap(),
            cfg.path().to_string_lossy().into_owned(),
        );
        studio.save(s).unwrap();
        let (tx, rx) = watch::channel(sample(avail));
        let gate = GateService::with_clock(rx, Arc::new(NullEmitter), dir.path().to_path_buf(), limits, tokio_ms);
        let watch = gate.spawn_watch();
        let api = Arc::new(FakeApi::default());
        // Every created space gets its own pane id.
        for i in 1..=9 {
            api.reply(
                "workspace.create",
                Ok(json!({"workspace": {"workspace_id": format!("w{i}")}, "root_pane": {"pane_id": format!("w{i}:p1")}})),
            );
        }
        api.reply("session.snapshot", Err("tidak terattach".into()));
        Fx {
            studio,
            repo,
            _cfg: cfg,
            _studio_dir: studio_dir,
            svc: QueueService::new(dir.path(), Arc::new(NullEmitter)),
            gate,
            api,
            panes: Arc::new(FakePanes::new()),
            alerts: Arc::default(),
            tx,
            dir,
            _watch: watch,
        }
    }

    impl Fx {
        fn start(&self) -> JoinHandle<()> {
            Scheduler {
                svc: self.svc.clone(),
                gate: self.gate.clone(),
                api: self.api.clone(),
                panes: self.panes.clone(),
                notifier: self.alerts.clone(),
                sample: self.tx.subscribe(),
                studio: self.studio.clone(),
            }
            .spawn()
        }

        /// A persona task in the repo folder (its project config dir has the persona).
        fn add_persona(&self, title: &str, persona: &str) -> String {
            let spec = TaskSpec {
                title: title.into(),
                prompt: "kerjakan lalu berhenti".into(),
                session: "hs-p2c".into(),
                cwd: self.repo.path().to_string_lossy().into_owned(),
                persona: Some(persona.into()),
                ..Default::default()
            };
            self.svc.add(spec).unwrap().0.id
        }

        fn holder(pane: &str) -> crate::gate::lease::LeaseHolder {
            crate::gate::lease::LeaseHolder { session: "hs-p2c".into(), pane: pane.into() }
        }

        fn add(&self, title: &str) -> String {
            let spec = TaskSpec {
                title: title.into(),
                prompt: "balas OK lalu berhenti".into(),
                session: "hs-p2c".into(),
                cwd: self.dir.path().to_string_lossy().into_owned(),
                ..Default::default()
            };
            self.svc.add(spec).unwrap().0.id
        }

        fn states(&self) -> Vec<TaskState> {
            self.svc.snapshot().tasks.into_iter().map(|t| t.state).collect()
        }

        fn running(&self) -> usize {
            self.svc.snapshot().running()
        }

        /// Advances paused time by `secs` and delivers a fresh sample.
        async fn at(&self, secs: u64, avail: u64) {
            tokio::time::sleep(Duration::from_secs(secs)).await;
            self.tx.send(sample(avail)).unwrap();
            settle().await;
        }
    }

    async fn settle() {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn scheduler_respects_gap_and_max_active() {
        let f = fx(10_240);
        for t in ["satu", "dua", "tiga"] {
            f.add(t);
        }
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.running(), 1, "t0: one launched");
        assert_eq!(f.states()[0], TaskState::Active);
        assert_eq!(f.api.count("agent.prompt"), 1);
        f.at(59, 10_240).await;
        assert_eq!(f.running(), 1, "t60: the gap holds the second");
        f.at(61, 10_240).await;
        assert_eq!(f.running(), 2, "t121: second launched");
        f.at(120, 10_240).await;
        assert_eq!(f.running(), 2, "t241: max active holds the third");
        assert_eq!(f.states()[2], TaskState::Queued);
        assert_eq!(f.api.count("agent.prompt"), 2, "never more launches than the gate allows");
        // The first agent works, then goes idle: its slot frees and the third launches.
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Working), ("w2:p1", AgentStatus::Working)]);
        settle().await;
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Idle), ("w2:p1", AgentStatus::Blocked)]);
        settle().await;
        assert_eq!(f.states()[0], TaskState::Active, "one idle reading is not enough");
        f.at(5, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Done, "second fresh idle reading frees the slot");
        assert_eq!(f.states()[1], TaskState::Active, "blocked still runs");
        f.at(2, 10_240).await;
        assert_eq!(f.states()[2], TaskState::Active);
        assert_eq!(f.api.count("agent.prompt"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn critical_pauses_queue() {
        let f = fx(10_240);
        let _s = f.start();
        f.at(1, 3_000).await;
        assert!(f.svc.snapshot().paused);
        f.at(2, 3_000).await;
        let alerts = f.alerts.0.lock().unwrap().clone();
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(alerts[0].0, "Antrian dijeda");
        assert!(alerts[0].1.starts_with("Memori kritis (2,9 GB tersisa)"), "{}", alerts[0].1);
        // Nothing launches while paused, and resuming stays the user's call.
        f.add("x");
        f.at(2, 10_240).await;
        assert!(f.svc.snapshot().paused);
        assert_eq!(f.running(), 0);
        f.svc.set_paused(false).unwrap();
        settle().await;
        assert_eq!(f.running(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn critical_pause_follows_the_sampler_level_too() {
        let f = fx(10_240);
        let _s = f.start();
        // 4 200 MB is LOW by the line, but the sampler has not recovered from CRITICAL yet.
        tokio::time::sleep(Duration::from_secs(1)).await;
        f.tx.send(Sample { level: Level::Critical, ..sample(4_200) }).unwrap();
        settle().await;
        assert!(f.svc.snapshot().paused);
        assert_eq!(f.alerts.0.lock().unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn corrupt_queue_file_keeps_last_state_and_pauses() {
        let f = fx(10_240);
        f.svc.set_alert(f.alerts.clone());
        f.add("satu");
        f.add("dua");
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.running(), 1);
        std::fs::write(f.svc.path(), b"{rusak").unwrap();
        // Far past the gap and with plenty of memory: still nothing new launches.
        f.at(300, 10_240).await;
        f.at(300, 10_240).await;
        let v = f.svc.view();
        assert!(v.corrupt && v.paused);
        assert_eq!(v.tasks.len(), 2, "last good content, not an empty queue");
        assert_eq!(f.running(), 1);
        assert_eq!(f.gate.state().queue_active, 1);
        assert_eq!(f.api.count("agent.prompt"), 1);
        let alerts = f.alerts.0.lock().unwrap().clone();
        assert_eq!(alerts.iter().filter(|a| a.0 == CORRUPT_TITLE).count(), 1, "told once: {alerts:?}");
        // Resuming writes the last good content back and sets the corrupt file aside.
        f.svc.set_paused(false).unwrap();
        let on_disk: QueueFile = read_json(f.svc.path()).unwrap();
        assert_eq!(on_disk.tasks.len(), 2);
        assert!(!on_disk.paused);
        assert!(!f.svc.view().corrupt);
        let aside = std::fs::read_dir(f.dir.path())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".corrupt-"))
            .count();
        assert_eq!(aside, 1);
    }

    #[test]
    fn queue_file_is_read_again_only_when_it_changed() {
        let dir = tempfile::tempdir().unwrap();
        let svc = QueueService::new(dir.path(), Arc::new(NullEmitter));
        let spec = |t: &str| TaskSpec {
            title: t.into(),
            prompt: "balas OK".into(),
            session: "hs-test".into(),
            cwd: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        svc.add(spec("satu")).unwrap();
        assert_eq!(svc.snapshot().tasks.len(), 1);
        // Same size and mtime: the cached copy is used, the file is not parsed.
        let path = svc.path().to_path_buf();
        let before = std::fs::metadata(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap().replace("\"satu\"", "\"sat2\"");
        std::fs::write(&path, &text).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(before.modified().unwrap()).unwrap();
        assert_eq!(svc.snapshot().tasks[0].spec.title, "satu");
        // A real change (CLI without the GUI) is picked up.
        crate::queue::add_in_file(&path, spec("dua"), Local::now()).unwrap();
        let titles: Vec<_> = svc.snapshot().tasks.into_iter().map(|t| t.spec.title).collect();
        assert_eq!(titles, ["sat2", "dua"]);
    }

    #[tokio::test(start_paused = true)]
    async fn stopped_session_fails_the_task_and_the_next_one_runs() {
        let f = fx(10_240);
        f.api.reply("ping", Err("io error: connection refused".into()));
        f.api.reply("ping", Ok(json!({})));
        f.add("satu");
        f.add("dua");
        let _s = f.start();
        f.at(1, 10_240).await;
        let s = f.states();
        assert_eq!(s[0], TaskState::Failed { message: "session hs-p2c tidak jalan".into() });
        assert_eq!(s[1], TaskState::Active);
    }

    #[tokio::test(start_paused = true)]
    async fn launch_failure_and_stuck_launch_fail_without_relaunch() {
        let f = fx(10_240);
        f.api.reply("agent.start", Err("pane_busy: x".into()));
        f.add("satu");
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Failed { message: "gagal menjalankan agent: pane_busy: x".into() });
        assert_eq!(f.alerts.0.lock().unwrap().len(), 1);
        f.at(300, 10_240).await;
        assert_eq!(f.api.count("agent.start"), 1, "never relaunched");
    }

    fn snapshot_with(panes: &[(&str, &str)]) -> Value {
        json!({"snapshot": {
            "workspaces": [{"workspace_id": "w1"}],
            "tabs": [{"tab_id": "w1:t1", "workspace_id": "w1"}],
            "panes": panes.iter().map(|(id, st)| json!({"pane_id": id, "tab_id": "w1:t1", "workspace_id": "w1", "agent_status": st})).collect::<Vec<_>>()
        }})
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_after_agent_start_keeps_the_task_counted() {
        let f = fx(10_240);
        f.api.reply("agent.prompt", Err(crate::queue::launch::tests::HANG.into()));
        f.add("satu");
        f.add("dua");
        let _s = f.start();
        f.at(1, 10_240).await;
        let t = f.svc.snapshot().tasks[0].clone();
        assert_eq!(t.state, TaskState::Launching);
        assert_eq!(t.pane_id.as_deref(), Some("w1:p1"), "ids saved as soon as the space exists");
        assert_eq!(t.workspace_id.as_deref(), Some("w1"));
        f.at(60, 10_240).await;
        let t = f.svc.snapshot().tasks[0].clone();
        assert_eq!(t.state, TaskState::Active, "the agent may run: still counted");
        assert_eq!(t.message.as_deref(), Some("gagal mengirim prompt: waktu habis"));
        assert_eq!(f.alerts.0.lock().unwrap().len(), 1);
        // Its pane goes away: the slot frees and the next task launches.
        f.api.set("session.snapshot", Ok(snapshot_with(&[])));
        f.at(130, 10_240).await;
        f.at(16, 10_240).await;
        let s = f.states();
        assert_eq!(s[0], TaskState::Failed { message: "pane ditutup".into() });
        assert!(matches!(s[1], TaskState::Launching | TaskState::Active), "{s:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn start_failure_fails_but_keeps_the_space_ids() {
        let f = fx(10_240);
        f.api.reply("agent.start", Err("pane_busy: x".into()));
        f.add("satu");
        let _s = f.start();
        f.at(1, 10_240).await;
        let t = f.svc.snapshot().tasks[0].clone();
        assert_eq!(t.state, TaskState::Failed { message: "gagal menjalankan agent: pane_busy: x".into() });
        assert_eq!((t.workspace_id.as_deref(), t.pane_id.as_deref()), (Some("w1"), Some("w1:p1")));
    }

    #[tokio::test(start_paused = true)]
    async fn working_then_idle_between_snapshots_is_done() {
        let f = fx(10_240);
        let sink = Arc::new(Sink::default());
        f.svc.set_inbox(sink.clone());
        f.add("satu");
        // Not attached: only snapshots, which never catch it working.
        f.api.set("session.snapshot", Ok(snapshot_with(&[("w1:p1", "idle")])));
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Active, "idle right after launch is not done yet");
        let early = f.api.count("session.snapshot");
        f.at(5, 10_240).await;
        assert!(f.api.count("session.snapshot") > early, "an unthrottled look about 5 s after launch");
        // T+16: the cached reading is from T+5, too early to count.
        f.at(10, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Active, "stale cached idle does not free the slot");
        // T+21: first fresh idle reading; T+36: second one.
        f.at(5, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Active, "one fresh reading is not enough");
        f.at(15, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Done);
        assert_eq!(f.running(), 0);
        let got = sink.0.lock().unwrap();
        assert_eq!(got.len(), 1, "one inbox entry, no more");
        assert_eq!(got[0].kind, EntryKind::QueueDone);
        assert_eq!((got[0].title.as_str(), got[0].body.as_str()), ("Task antrian selesai", "satu"));
        assert_eq!(got[0].place.as_deref(), Some("hs-p2c"));
    }

    #[tokio::test(start_paused = true)]
    async fn quiet_readings_close_together_count_once() {
        let f = fx(10_240);
        f.add("satu");
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Active);
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Idle)]);
        f.at(15, 10_240).await; // T+16: first fresh idle reading
        tokio::time::sleep(Duration::from_millis(10)).await;
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Idle)]);
        settle().await; // T+16.01: a second event right after
        assert_eq!(f.states()[0], TaskState::Active, "one transient idle never frees the slot");
        f.at(5, 10_240).await; // T+21
        assert_eq!(f.states()[0], TaskState::Done);
    }

    #[tokio::test(start_paused = true)]
    async fn agent_gone_from_its_pane_is_done() {
        let f = fx(10_240);
        f.add("satu");
        f.api.set("session.snapshot", Ok(snapshot_with(&[("w1:p1", "unknown")])));
        let _s = f.start();
        for _ in 0..3 {
            f.at(10, 10_240).await;
        }
        assert_eq!(f.states()[0], TaskState::Active, "one fresh look with no agent is not enough");
        f.at(16, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Done);
    }

    #[tokio::test(start_paused = true)]
    async fn never_ready_agent_stays_counted_until_its_space_closes() {
        let f = fx(10_240);
        f.api.reply("agent.start", Ok(json!({"agent": {"launch_pending": true}})));
        f.api.reply("agent.get", Ok(json!({"agent": {"interactive_ready": false}})));
        f.api.set("session.snapshot", Ok(snapshot_with(&[("w1:p1", "unknown"), ("w2:p1", "unknown"), ("w3:p1", "unknown")])));
        f.add("satu");
        f.add("dua");
        f.add("tiga");
        let _s = f.start();
        for _ in 0..30 {
            f.at(15, 10_240).await;
        }
        let t = f.svc.snapshot().tasks[0].clone();
        assert_eq!(t.state, TaskState::Active);
        assert!(!t.agent_ready);
        assert!(t.message.as_deref().unwrap().starts_with("agent tidak siap"));
        assert_eq!(f.running(), 2);
        assert_eq!(f.api.count("agent.start"), 2, "the third waits: both slots stay held");
        // The user closes the spaces.
        f.api.set("session.snapshot", Ok(snapshot_with(&[])));
        f.at(16, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Failed { message: "pane ditutup".into() });
        assert_eq!(f.states()[1], TaskState::Failed { message: "pane ditutup".into() });
    }

    #[tokio::test(start_paused = true)]
    async fn restart_with_snapshot_errors_keeps_tasks_active() {
        let f = fx(10_240);
        let a = f.add("aktif");
        let b = f.add("meluncur");
        f.svc
            .update(|q| {
                for (id, state) in [(&a, TaskState::Active), (&b, TaskState::Launching)] {
                    let t = q.get_mut(id).unwrap();
                    t.state = state;
                    t.workspace_id = Some("w1".into());
                    t.pane_id = Some(format!("w1:{id}"));
                }
            })
            .unwrap();
        let _s = f.start();
        f.at(60, 10_240).await;
        assert_eq!(f.states(), [TaskState::Active, TaskState::Active]);
        assert_eq!(f.running(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn restart_while_launching_with_a_space_checks_the_pane() {
        let f = fx(10_240);
        let a = f.add("ada");
        let b = f.add("tanpa pane");
        f.svc
            .update(|q| {
                for (id, pane) in [(&a, Some("w1:p1")), (&b, None)] {
                    let t = q.get_mut(id).unwrap();
                    t.state = TaskState::Launching;
                    t.workspace_id = pane.map(|_| "w1".to_string());
                    t.pane_id = pane.map(Into::into);
                }
            })
            .unwrap();
        f.api.set("session.snapshot", Ok(snapshot_with(&[("w1:p1", "working")])));
        let _s = f.start();
        settle().await;
        let s = f.states();
        assert_eq!(s[0], TaskState::Active);
        assert_eq!(s[1], TaskState::Failed { message: LOST_MESSAGE.into() });
        assert_eq!(f.api.count("agent.start"), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn restart_reconciles_running_tasks() {
        let f = fx(10_240);
        let a = f.add("masih ada");
        let b = f.add("hilang");
        let c = f.add("meluncur");
        f.svc
            .update(|q| {
                for (id, pane, state) in [(&a, "w1:p1", TaskState::Active), (&b, "w7:p1", TaskState::Active), (&c, "", TaskState::Launching)] {
                    let t = q.get_mut(id).unwrap();
                    t.state = state;
                    t.pane_id = (!pane.is_empty()).then(|| pane.to_string());
                }
            })
            .unwrap();
        f.api.set("session.snapshot", Ok(json!({"snapshot": {
            "workspaces": [{"workspace_id": "w1"}],
            "tabs": [{"tab_id": "w1:t1", "workspace_id": "w1"}],
            "panes": [{"pane_id": "w1:p1", "tab_id": "w1:t1", "workspace_id": "w1"}]
        }})));
        let _s = f.start();
        settle().await;
        let s = f.states();
        assert_eq!(s[0], TaskState::Active);
        assert_eq!(s[1], TaskState::Failed { message: LOST_MESSAGE.into() });
        assert_eq!(s[2], TaskState::Failed { message: LOST_MESSAGE.into() });
        assert_eq!(f.api.count("agent.start"), 0, "nothing relaunched");
    }

    #[tokio::test(start_paused = true)]
    async fn launch_gap_survives_a_restart() {
        let f = fx(10_240);
        let a = f.add("baru diluncurkan");
        f.add("berikutnya");
        f.svc
            .update(|q| {
                let t = q.get_mut(&a).unwrap();
                t.state = TaskState::Done;
                t.launched = Some(Local::now() - chrono::TimeDelta::seconds(30));
            })
            .unwrap();
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.running(), 0, "90 s of the gap are left");
        f.at(90, 10_240).await;
        assert_eq!(f.running(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn cancelling_the_waiting_head_moves_on() {
        let f = fx(5_000); // TIGHT: held
        let a = f.add("satu");
        f.add("dua");
        let _s = f.start();
        f.at(1, 5_000).await;
        assert_eq!(f.running(), 0);
        f.svc.cancel(&a).unwrap();
        f.at(1, 10_240).await;
        let s = f.states();
        assert_eq!(s[0], TaskState::Cancelled);
        assert_eq!(s[1], TaskState::Active);
    }

    fn fe_limits(fe: u8, total: u8) -> Limits {
        Limits {
            gate_slots: [("assistant:fe".to_string(), fe), ("assistant:total".to_string(), total)].into(),
            ..Limits::default()
        }
    }

    fn starts(f: &Fx) -> Vec<Value> {
        f.api.calls.lock().unwrap().iter().filter(|c| c.1 == "agent.start").map(|c| c.2.clone()).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn persona_task_holds_assistant_slot() {
        let f = fx_with(10_240, fe_limits(1, 2));
        let a = f.add_persona("satu", "fe-assistant");
        f.add_persona("dua", "fe-assistant");
        let _s = f.start();
        f.at(1, 10_240).await;
        let s = starts(&f);
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0]["args"], json!(["--agent", "studio-fe-assistant"]));
        assert_eq!(s[0]["pane_id"], "w1:p1");
        // The slots moved to the task's pane; nothing is left on the pending holder.
        let pane = f.gate.holder_leases(&Fx::holder("w1:p1"));
        assert_eq!(pane.len(), 2, "{pane:?}");
        assert!(f.gate.holder_leases(&Fx::holder(&format!("pending:queue-{a}"))).is_empty());
        // The pane's environment carries the project's config dir.
        let create = f.api.calls.lock().unwrap().iter().find(|c| c.1 == "workspace.create").unwrap().2.clone();
        assert!(create["env"]["CLAUDE_CONFIG_DIR"].as_str().is_some(), "{create}");
        // The second one waits for the field's slot, however long the gap.
        f.at(200, 10_240).await;
        assert_eq!(starts(&f).len(), 1, "slot assistant:fe is full");
        assert_eq!(f.states()[1], TaskState::Queued);
        // First task works, then idles: its slots free and the second launches.
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Working)]);
        settle().await;
        f.panes.set("hs-p2c", &[("w1:p1", AgentStatus::Idle)]);
        f.at(6, 10_240).await;
        f.at(6, 10_240).await;
        f.at(6, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Done);
        assert!(f.gate.holder_leases(&Fx::holder("w1:p1")).is_empty(), "slots freed with the task");
        f.at(1, 10_240).await;
        assert_eq!(starts(&f).len(), 2, "second task launched");
        assert_eq!(f.gate.holder_leases(&Fx::holder("w2:p1")).len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn plain_task_ignores_assistant_gates() {
        let f = fx_with(10_240, fe_limits(1, 2));
        let (out, _r, _c) = ReplySink::test_pair(1);
        let name = crate::gate::GateName::assistant("fe").unwrap();
        f.gate.lease_slot(name, None, Fx::holder("other"), 5, &out).await.unwrap();
        // The plain task is at the head.
        f.add("biasa");
        f.add_persona("asisten", "fe-assistant");
        let _s = f.start();
        f.at(1, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Active);
        assert_eq!(starts(&f).len(), 1);
        assert_eq!(starts(&f)[0].get("args"), None);
        assert!(f.gate.holder_leases(&Fx::holder("w1:p1")).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn persona_wait_retries_past_the_lease_cap_and_cancel_frees_slots() {
        let f = fx_with(10_240, fe_limits(1, 1));
        let (out, _r, _c) = ReplySink::test_pair(1);
        let fe = crate::gate::GateName::assistant("fe").unwrap();
        f.gate.lease_slot(fe, None, Fx::holder("other"), 5, &out).await.unwrap();
        let a = f.add_persona("satu", "fe-assistant");
        let _s = f.start();
        // Past one 600 s wait: the task keeps waiting, nothing launched, still queued.
        f.at(700, 10_240).await;
        assert_eq!(starts(&f).len(), 0);
        assert_eq!(f.states()[0], TaskState::Queued);
        // The field slot frees: the task takes it, then cancel returns what it holds.
        f.gate.release_holder(&Fx::holder("other"), true);
        f.svc.cancel(&a).unwrap();
        f.at(1, 10_240).await;
        assert_eq!(f.states()[0], TaskState::Cancelled);
        assert!(f.gate.holder_leases(&Fx::holder(&format!("pending:queue-{a}"))).is_empty());
        assert_eq!(starts(&f).len(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn persona_not_installed_fails_without_slots() {
        let f = fx_with(10_240, fe_limits(1, 1));
        std::fs::remove_file(f._cfg.path().join("agents/studio-fe-assistant.md")).unwrap();
        let a = f.add_persona("satu", "fe-assistant");
        let _s = f.start();
        f.at(1, 10_240).await;
        match &f.states()[0] {
            TaskState::Failed { message } => assert!(message.contains("belum terpasang"), "{message}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(starts(&f).len(), 0);
        assert!(f.gate.holder_leases(&Fx::holder(&format!("pending:queue-{a}"))).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn failed_launch_before_space_frees_pending_slots() {
        let f = fx_with(10_240, fe_limits(1, 1));
        f.api.set("workspace.create", Err("herdr down".into()));
        let a = f.add_persona("satu", "fe-assistant");
        let _s = f.start();
        f.at(1, 10_240).await;
        assert!(matches!(f.states()[0], TaskState::Failed { .. }), "{:?}", f.states());
        assert!(f.gate.holder_leases(&Fx::holder(&format!("pending:queue-{a}"))).is_empty());
        let fe = crate::gate::GateName::assistant("fe").unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.gate.lease_slot(fe, None, Fx::holder("again"), 5, &out).await.expect("slot is free again");
    }

    #[tokio::test(start_paused = true)]
    async fn persona_with_field_limit_zero_fails_at_once() {
        let f = fx_with(10_240, fe_limits(0, 2));
        f.add_persona("satu", "fe-assistant");
        f.add("biasa");
        let _s = f.start();
        f.at(1, 10_240).await;
        match &f.states()[0] {
            TaskState::Failed { message } => assert_eq!(message, "Asisten bidang fe dimatikan (batas 0)"),
            other => panic!("{other:?}"),
        }
        assert_eq!(f.states()[1], TaskState::Active, "the queue is not blocked");
    }
}
