use super::persist::{self, Persisted, STATE_FILE};
use crate::herdr::{
    HerdrBin, HerdrError, SubMsg, call, ensure_running, list_sessions, resolve_bin,
    spawn_subscription, validate_new_name,
};
#[cfg(all(test, unix))]
use crate::herdr::EventEnvelope;
use crate::herdr::SessionInfo;
use crate::model::{AgentStatus, Applied, SessionView, status_transitions};
use crate::notify;
use crate::pty::{OnData, PtyHost};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::task::JoinHandle;

pub const ALLOWED_METHODS: &[&str] = &[
    "workspace.focus",
    "workspace.create",
    "workspace.close",
    "tab.focus",
    "tab.create",
    "tab.close",
    "pane.focus",
    "pane.send_text",
    "pane.send_keys",
    "worktree.create",
    "worktree.remove",
    "workspace.rename",
    "tab.rename",
    "pane.rename",
    "pane.split",
    "pane.zoom",
    "pane.move",
    "pane.close",
    "pane.read",
    "pane.process_info",
    "layout.apply",
    "layout.export",
    "workspace.move",
    "workspace.move_block",
];

pub const EV_VIEW: &str = "session-view";
pub const EV_STATUS: &str = "session-status";
pub const EV_FOCUS: &str = "focus-target";
pub const EV_BRANCH: &str = "branch-changed";
pub const EV_FILE_CHANGED: &str = "file-changed";
pub const EV_DIR_CHANGED: &str = "dir-changed";

/// Quiet time after the last resync request. Longer than herdr's 100 ms pace
/// when it replays history to a new subscriber, so a replay coalesces.
const RESYNC_DEBOUNCE: Duration = Duration::from_millis(120);
/// A pending resync waits at most this long after its first request.
const RESYNC_MAX_WAIT: Duration = Duration::from_millis(600);
/// After subscribing, events closer together than this are taken as herdr's
/// history replay (paced at about 100 ms): they only schedule snapshots. The
/// first longer gap ends the replay.
const REPLAY_GAP: Duration = Duration::from_millis(250);
/// A replay window ends after this long at the latest, even without a gap
/// (a busy session can keep events closer than `REPLAY_GAP` for good).
const REPLAY_MAX: Duration = Duration::from_secs(60);
/// ... or after this many events were held back as history.
const REPLAY_MAX_EVENTS: u32 = 600;
/// `pane_updated` carries no `state_change_seq`; a snapshot this long after an
/// agent status change refreshes it (one per burst).
const STATUS_RESYNC: Duration = Duration::from_millis(300);
/// herdr's history replay after subscribing: events closer than `REPLAY_GAP`
/// are history. The window ends at the first longer gap, after `REPLAY_MAX`,
/// or after `REPLAY_MAX_EVENTS` held-back events, whichever comes first.
#[derive(Debug)]
pub(crate) struct ReplayWindow {
    open: bool,
    started: tokio::time::Instant,
    last: tokio::time::Instant,
    held: u32,
}

impl ReplayWindow {
    pub(crate) fn closed() -> Self {
        let now = tokio::time::Instant::now();
        ReplayWindow { open: false, started: now, last: now, held: 0 }
    }

    /// Starts a window at `now` (a new subscription).
    pub(crate) fn open(&mut self, now: tokio::time::Instant) {
        *self = ReplayWindow { open: true, started: now, last: now, held: 0 };
    }

    /// Restarts the gap timer (a snapshot just ran).
    pub(crate) fn touch(&mut self, now: tokio::time::Instant) {
        self.last = now;
    }

    /// True when the event at `now` is history and must not be applied.
    pub(crate) fn holds(&mut self, now: tokio::time::Instant) -> bool {
        if !self.open {
            return false;
        }
        let gap = now.saturating_duration_since(self.last) > REPLAY_GAP;
        let too_long = now.saturating_duration_since(self.started) >= REPLAY_MAX;
        if gap || too_long || self.held >= REPLAY_MAX_EVENTS {
            self.open = false;
            return false;
        }
        self.last = now;
        self.held += 1;
        true
    }
}

/// Window activation within this time after a notification opens its target.
const REFOCUS_WINDOW: Duration = Duration::from_secs(60);

pub fn check_method(method: &str) -> Result<(), String> {
    if ALLOWED_METHODS.contains(&method) {
        Ok(())
    } else {
        Err("method tidak diizinkan".into())
    }
}

/// Event sink to the frontend; implemented for `tauri::AppHandle`.
pub trait Emitter: Send + Sync {
    fn emit(&self, event: &str, payload: Value);
}

/// Shows a desktop notification for an agent status change.
pub trait Notifier: Send + Sync {
    fn notify(&self, n: AgentNotice);
}

/// One agent notification, built only after `notify::suppress` let it through.
#[derive(Debug, Clone)]
pub struct AgentNotice {
    pub target: FocusTarget,
    pub kind: notify::NotifyKind,
    pub title: String,
    pub body: String,
    /// "session › space"
    pub place: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusTarget {
    pub name: String,
    pub workspace_id: String,
    pub pane_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Connecting,
    Running,
    Stopped,
    Error,
}

pub fn status_payload(name: &str, status: Status, message: Option<String>) -> Value {
    let mut v = json!({"name": name, "status": status});
    if let Some(m) = message {
        v["message"] = Value::String(m);
    }
    v
}

/// Deadline of the next resync snapshot. Each request may push it later, but
/// never past `RESYNC_MAX_WAIT` (or the request's own delay, when longer)
/// after the first request since the last snapshot.
#[derive(Debug, Default)]
struct Resync {
    first: Option<tokio::time::Instant>,
    at: Option<tokio::time::Instant>,
}

impl Resync {
    fn request(&mut self, now: tokio::time::Instant, delay: Duration) {
        let first = *self.first.get_or_insert(now);
        let cap = first + RESYNC_MAX_WAIT.max(delay);
        let want = self.at.map_or(now + delay, |at| at.max(now + delay));
        self.at = Some(want.min(cap));
    }

    fn at(&self) -> Option<tokio::time::Instant> {
        self.at
    }

    fn clear(&mut self) {
        *self = Resync::default();
    }
}

fn err(e: HerdrError) -> String {
    e.to_string()
}

struct Entry {
    socket: PathBuf,
    pty: Option<Arc<PtyHost>>,
    sub: JoinHandle<()>,
    worker: JoinHandle<()>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.sub.abort();
        self.worker.abort();
        if let Some(p) = &self.pty {
            p.kill();
        }
    }
}

#[derive(Default)]
struct FocusState {
    active: Option<String>,
    window_focused: bool,
    last_notified: Option<(FocusTarget, Instant)>,
}

/// Panes of an attached session as last seen, for the memory watcher.
#[derive(Debug, Clone)]
pub struct SessionPanes {
    pub session: String,
    pub socket: PathBuf,
    pub panes: Vec<(String, AgentStatus)>,
}

/// Panes of `view` with the agent status of the last snapshot (`confirmed`) where that
/// snapshot has the pane. An event-applied status counts only for a pane no snapshot has
/// seen yet; a status change from an event is confirmed by the resync it schedules.
pub(crate) fn snapshot_backed_panes(view: &SessionView, confirmed: Option<&SessionView>) -> Vec<(String, AgentStatus)> {
    view.panes
        .iter()
        .map(|p| {
            let status = confirmed
                .and_then(|c| c.panes.iter().find(|q| q.id == p.id))
                .map_or(p.agent_status, |q| q.agent_status);
            (p.id.clone(), status)
        })
        .collect()
}

pub struct Registry {
    /// Cached once found; a miss is looked up again (herdr may be installed meanwhile).
    bin: Mutex<Option<HerdrBin>>,
    app_data: PathBuf,
    emitter: Arc<dyn Emitter>,
    notifier: Arc<dyn Notifier>,
    sessions: Mutex<HashMap<String, Entry>>,
    sockets: Mutex<HashMap<String, PathBuf>>,
    /// Serializes attach/detach per session name.
    name_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Bumped by detach; an attach started under an older value is stale.
    generations: Mutex<HashMap<String, u64>>,
    /// Last `session-view` / `session-status` payload per session, re-sent on re-attach.
    last_view: Mutex<HashMap<String, Value>>,
    last_status: Mutex<HashMap<String, Value>>,
    /// Pane ids and agent status per attached session (typed copy of the last view).
    last_panes: Mutex<HashMap<String, Vec<(String, AgentStatus)>>>,
    /// PTY size (cols, rows) last applied per session; the layout in a view
    /// describes this size.
    pty_sizes: Mutex<HashMap<String, (u16, u16)>>,
    /// Bumped whenever `last_panes` changes; the task queue waits on it.
    panes_changed: tokio::sync::watch::Sender<u64>,
    save_lock: tokio::sync::Mutex<()>,
    focus: Mutex<FocusState>,
    explorer_watch: Mutex<Option<Arc<crate::fs::watch::ExplorerWatch>>>,
    /// Bumped by every `fs_watch_set`; a clear carrying an older value is stale.
    explorer_watch_gen: Mutex<u64>,
}

/// What `fs_watch_set` returns: how many paths are watched and the token a later clear must carry.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct WatchSet {
    pub count: usize,
    pub token: u64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Registry {
    /// `bin = None` resolves the herdr binary lazily on first use.
    pub fn new(
        bin: Option<HerdrBin>,
        app_data: PathBuf,
        emitter: Arc<dyn Emitter>,
        notifier: Arc<dyn Notifier>,
    ) -> Arc<Self> {
        Arc::new(Registry {
            bin: Mutex::new(bin),
            app_data,
            emitter,
            notifier,
            sessions: Mutex::new(HashMap::new()),
            sockets: Mutex::new(HashMap::new()),
            name_locks: Mutex::new(HashMap::new()),
            generations: Mutex::new(HashMap::new()),
            last_view: Mutex::new(HashMap::new()),
            last_status: Mutex::new(HashMap::new()),
            last_panes: Mutex::new(HashMap::new()),
            pty_sizes: Mutex::new(HashMap::new()),
            panes_changed: tokio::sync::watch::Sender::new(0),
            save_lock: tokio::sync::Mutex::new(()),
            focus: Mutex::new(FocusState { window_focused: true, ..Default::default() }),
            explorer_watch: Mutex::new(None),
            explorer_watch_gen: Mutex::new(0),
        })
    }

    async fn bin(&self) -> Result<HerdrBin, String> {
        if let Some(b) = lock(&self.bin).clone() {
            return Ok(b);
        }
        let b = tokio::task::spawn_blocking(|| resolve_bin().map_err(err))
            .await
            .unwrap_or_else(|e| Err(e.to_string()))?;
        *lock(&self.bin) = Some(b.clone());
        Ok(b)
    }

    /// Installs herdr with its official installer unless it is already found.
    pub async fn install_herdr(&self) -> Result<(), String> {
        if self.bin().await.is_ok() {
            return Ok(());
        }
        tokio::task::spawn_blocking(crate::herdr::install::install)
            .await
            .map_err(|e| e.to_string())??;
        self.bin().await.map(|_| ()).map_err(|e| {
            format!("herdr sudah dipasang tapi belum ditemukan ({e}). Tutup lalu buka lagi Adinverse Studio.")
        })
    }

    fn emit_status(&self, name: &str, status: Status, message: Option<String>) {
        let payload = status_payload(name, status, message);
        lock(&self.last_status).insert(name.to_string(), payload.clone());
        self.emitter.emit(EV_STATUS, payload);
    }

    fn name_lock(&self, name: &str) -> Arc<tokio::sync::Mutex<()>> {
        lock(&self.name_locks).entry(name.to_string()).or_default().clone()
    }

    fn generation(&self, name: &str) -> u64 {
        lock(&self.generations).get(name).copied().unwrap_or(0)
    }

    fn remember_socket(&self, name: &str, socket: PathBuf) {
        lock(&self.sockets).insert(name.to_string(), socket);
    }

    // ---- persistence ----

    pub fn data_dir(&self) -> &Path {
        &self.app_data
    }

    /// Attached sessions with a known socket and their panes.
    pub fn pane_snapshot(&self) -> Vec<SessionPanes> {
        let panes = lock(&self.last_panes).clone();
        let sockets = lock(&self.sockets);
        let mut out: Vec<SessionPanes> = panes
            .into_iter()
            .filter_map(|(session, panes)| {
                let socket = sockets.get(&session)?.clone();
                Some(SessionPanes { session, socket, panes })
            })
            .collect();
        out.sort_by(|a, b| a.session.cmp(&b.session));
        out
    }

    /// Panes and agent status of an attached session as last seen; `None` when it is not
    /// attached.
    pub fn panes_of(&self, session: &str) -> Option<Vec<(String, AgentStatus)>> {
        lock(&self.last_panes).get(session).cloned()
    }

    /// Changes whenever the panes of an attached session change.
    pub fn subscribe_panes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.panes_changed.subscribe()
    }

    fn bump_panes(&self) {
        self.panes_changed.send_modify(|n| *n = n.wrapping_add(1));
    }

    /// Backend-only herdr call without the frontend allow-list (`ALLOWED_METHODS`): the task
    /// queue launches agents with it. Never exposed as a command.
    pub async fn api_call(&self, name: &str, method: &str, params: Value) -> Result<Value, String> {
        let socket = self.socket_of(name).await?;
        call(&socket, method, params).await.map_err(err)
    }

    fn state_path(&self) -> PathBuf {
        self.app_data.join(STATE_FILE)
    }

    pub async fn load_persisted(&self) -> Persisted {
        let path = self.state_path();
        tokio::task::spawn_blocking(move || persist::load(&path)).await.unwrap_or_default()
    }

    pub async fn save_persisted(&self, p: Persisted) -> Result<(), String> {
        let _guard = self.save_lock.lock().await;
        let path = self.state_path();
        tokio::task::spawn_blocking(move || persist::save(&path, &p))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    /// Writes just the render mode to the state file (tray menu pick).
    pub async fn set_render_mode(&self, mode: &str) -> Result<(), String> {
        let _guard = self.save_lock.lock().await;
        let path = self.state_path();
        let mode = mode.to_string();
        tokio::task::spawn_blocking(move || persist::set_render_mode(&path, &mode))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    // ---- sessions ----

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, String> {
        let bin = self.bin().await?;
        let list = list_sessions(&bin).await.map_err(err)?;
        let mut sockets = lock(&self.sockets);
        for s in &list {
            sockets.insert(s.name.clone(), s.socket.clone());
        }
        Ok(list)
    }

    async fn socket_of(&self, name: &str) -> Result<PathBuf, String> {
        if let Some(s) = lock(&self.sockets).get(name) {
            return Ok(s.clone());
        }
        self.list_sessions()
            .await?
            .into_iter()
            .find(|s| s.name == name)
            .map(|s| s.socket)
            .ok_or_else(|| format!("session {name} tidak ditemukan"))
    }

    pub async fn create_session(&self, name: &str, cwd: &str) -> Result<(), String> {
        let bin = self.bin().await?;
        let existing = list_sessions(&bin).await.map_err(err)?;
        validate_new_name(name, &existing)?;
        let socket = ensure_running(&bin, name, Path::new(cwd)).await.map_err(err)?;
        self.remember_socket(name, socket);
        Ok(())
    }

    pub async fn stop_session(&self, name: &str) -> Result<(), String> {
        let bin = self.bin().await?;
        let mut cmd = tokio::process::Command::new(&bin.path);
        cmd.args(["session", "stop", name]).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("HERDR_") {
                cmd.env_remove(k);
            }
        }
        let out = cmd.output().await.map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "session stop gagal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    /// Ensures the server runs, attaches a PTY client and starts the event
    /// stream. A live PTY for `name` is reused: only its sink and size change,
    /// and the last view and status are emitted again.
    pub async fn attach(
        self: &Arc<Self>,
        name: &str,
        cols: u16,
        rows: u16,
        on_data: OnData,
    ) -> Result<(), String> {
        let generation = self.generation(name);
        let name_lock = self.name_lock(name);
        let _guard = name_lock.lock().await;
        if self.generation(name) != generation {
            return Ok(());
        }

        let existing = lock(&self.sessions).get(name).and_then(|e| e.pty.clone());
        if let Some(pty) = existing {
            // resize fails once the client has exited; then spawn a new one.
            if pty.resize(cols, rows).is_ok() {
                self.set_pty_size(name, cols, rows);
                pty.set_on_data(on_data);
                self.reemit(name);
                return Ok(());
            }
        }

        self.emit_status(name, Status::Connecting, None);
        let result = self.attach_new(name, cols, rows, on_data, generation).await;
        if let Err(e) = &result {
            self.emit_status(name, Status::Error, Some(e.clone()));
        }
        result
    }

    /// Label of a space in the last view sent for `session`, when known.
    pub fn space_label(&self, session: &str, workspace_id: &str) -> Option<String> {
        let views = lock(&self.last_view);
        let ws = views.get(session)?["view"]["workspaces"].as_array()?;
        ws.iter()
            .find(|w| w["id"].as_str() == Some(workspace_id))
            .and_then(|w| w["label"].as_str())
            .map(String::from)
    }

    /// Checkouts, repo roots and pane folders of every session view sent to the GUI.
    pub fn known_paths(&self) -> Vec<PathBuf> {
        let views = lock(&self.last_view);
        let mut out = Vec::new();
        for payload in views.values() {
            let v = &payload["view"];
            for w in v["workspaces"].as_array().into_iter().flatten() {
                for key in ["checkoutPath", "repoRoot"] {
                    if let Some(p) = w["worktree"][key].as_str() {
                        out.push(PathBuf::from(p));
                    }
                }
            }
            for p in v["panes"].as_array().into_iter().flatten() {
                if let Some(c) = p["cwd"].as_str() {
                    out.push(PathBuf::from(c));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn reemit(&self, name: &str) {
        let view = lock(&self.last_view).get(name).cloned();
        if let Some(mut v) = view {
            v["ptySize"] = self.pty_size_json(name);
            self.emitter.emit(EV_VIEW, v);
        }
        let status = lock(&self.last_status).get(name).cloned();
        if let Some(s) = status {
            self.emitter.emit(EV_STATUS, s);
        }
    }

    async fn attach_new(
        self: &Arc<Self>,
        name: &str,
        cols: u16,
        rows: u16,
        on_data: OnData,
        generation: u64,
    ) -> Result<(), String> {
        let bin = self.bin().await?;
        let cwd = list_sessions(&bin)
            .await
            .ok()
            .and_then(|l| l.into_iter().find(|s| s.name == name))
            .map(|s| s.dir)
            .filter(|d| d.is_dir())
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));
        let socket = ensure_running(&bin, name, &cwd).await.map_err(err)?;
        self.remember_socket(name, socket.clone());

        let cmd = bin.login_command(&["--session", name], &cwd);
        let pty = tokio::task::spawn_blocking(move || {
            PtyHost::spawn(cmd, cols, rows, on_data, Box::new(|| {}))
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)?;
        let pty = Arc::new(pty);

        if self.generation(name) != generation {
            // Detached while this attach was pending: drop the new client.
            pty.kill();
            return Ok(());
        }
        self.set_pty_size(name, cols, rows);
        let mut sessions = lock(&self.sessions);
        match sessions.get_mut(name) {
            Some(e) if e.socket == socket && !e.sub.is_finished() => {
                if let Some(old) = e.pty.replace(pty) {
                    old.kill();
                }
            }
            _ => {
                let (sub, worker) = self.start_stream(name, socket.clone());
                sessions.insert(
                    name.to_string(),
                    Entry { socket, pty: Some(pty), sub, worker },
                );
            }
        }
        Ok(())
    }

    fn start_stream(self: &Arc<Self>, name: &str, socket: PathBuf) -> (JoinHandle<()>, JoinHandle<()>) {
        let (tx, rx) = unbounded_channel();
        let sub = spawn_subscription(socket.clone(), tx);
        let worker = tokio::spawn(self.clone().run_stream(name.to_string(), socket, rx));
        (sub, worker)
    }

    /// Kills the PTY client and stops the event stream; the server keeps running.
    /// A pending attach for `name` becomes stale and drops what it spawned.
    pub async fn detach(&self, name: &str) {
        *lock(&self.generations).entry(name.to_string()).or_default() += 1;
        let name_lock = self.name_lock(name);
        let _guard = name_lock.lock().await;
        let entry = lock(&self.sessions).remove(name);
        drop(entry);
        lock(&self.last_view).remove(name);
        lock(&self.pty_sizes).remove(name);
        lock(&self.last_status).remove(name);
        lock(&self.last_panes).remove(name);
        self.bump_panes();
        self.prune_explorer_watch();
    }

    /// Replaces the explorer watch set. Paths outside `root` (or missing) are skipped silently.
    pub fn fs_watch_set(&self, root: &str, files: Vec<String>, dirs: Vec<String>) -> Result<WatchSet, String> {
        let canon = super::paths::allowed_root(self, root).map_err(|e| e.to_string())?;
        let resolve = |rels: Vec<String>| -> Vec<PathBuf> {
            rels.iter().filter_map(|r| crate::fs::safe::resolve(&canon, r).ok()).collect()
        };
        let (files, dirs) = (resolve(files), resolve(dirs));
        let watch = {
            let mut slot = lock(&self.explorer_watch);
            match slot.as_ref() {
                Some(w) => w.clone(),
                None => {
                    let em = self.emitter.clone();
                    let w = Arc::new(
                        crate::fs::watch::ExplorerWatch::new(Box::new(move |c| {
                            use crate::fs::watch::Change;
                            match c {
                                Change::File { root, rel, removed } => em.emit(
                                    EV_FILE_CHANGED,
                                    json!({"root": root, "rel": rel, "kind": if removed { "removed" } else { "modified" }}),
                                ),
                                Change::Dir { root, rel } => em.emit(EV_DIR_CHANGED, json!({"root": root, "rel": rel})),
                            }
                        }))?,
                    );
                    *slot = Some(w.clone());
                    w
                }
            }
        };
        // Held across the set so a clear cannot interleave with a newer set.
        let mut g = lock(&self.explorer_watch_gen);
        *g += 1;
        Ok(WatchSet { count: watch.set(root, &canon, files, dirs), token: *g })
    }

    /// Drops every explorer watch, unless a newer set happened since the one that returned `token`.
    /// No root check: the root may already be gone.
    pub fn fs_watch_clear(&self, token: u64) {
        let g = lock(&self.explorer_watch_gen);
        if *g != token {
            return;
        }
        let w = lock(&self.explorer_watch).clone();
        if let Some(w) = w {
            w.clear();
        }
    }

    /// Releases the explorer watches once their root is no longer a known space root.
    fn prune_explorer_watch(&self) {
        let Some(w) = lock(&self.explorer_watch).clone() else { return };
        if let Some(root) = w.root() {
            if super::paths::allowed_root(self, &root.to_string_lossy()).is_err() {
                w.clear();
            }
        }
    }

    /// Detaches every open session; servers keep running.
    pub async fn detach_all(&self) {
        let names: Vec<String> = lock(&self.sessions).keys().cloned().collect();
        for name in names {
            self.detach(&name).await;
        }
    }

    fn pty(&self, name: &str) -> Result<Arc<PtyHost>, String> {
        lock(&self.sessions)
            .get(name)
            .and_then(|e| e.pty.clone())
            .ok_or_else(|| format!("session {name} belum terattach"))
    }

    pub async fn pty_write(&self, name: &str, data: String) -> Result<(), String> {
        self.pty(name)?.write(data.as_bytes()).map_err(err)
    }

    pub fn pty_resize(&self, name: &str, cols: u16, rows: u16) -> Result<(), String> {
        self.pty(name)?.resize(cols, rows).map_err(err)?;
        self.set_pty_size(name, cols, rows);
        Ok(())
    }

    fn set_pty_size(&self, name: &str, cols: u16, rows: u16) {
        lock(&self.pty_sizes).insert(name.to_string(), (cols, rows));
    }

    /// `{cols, rows}` of the last applied PTY size, or null before the first.
    fn pty_size_json(&self, name: &str) -> Value {
        match lock(&self.pty_sizes).get(name) {
            Some(&(cols, rows)) => json!({"cols": cols, "rows": rows}),
            None => Value::Null,
        }
    }

    pub async fn herdr_call(&self, name: &str, method: &str, params: Value) -> Result<Value, String> {
        check_method(method)?;
        let socket = self.socket_of(name).await?;
        call(&socket, method, params).await.map_err(err)
    }

    // ---- event stream ----

    async fn snapshot(name: &str, socket: &Path) -> Result<SessionView, HerdrError> {
        let r = call(socket, "session.snapshot", json!({})).await?;
        SessionView::from_snapshot(name, r.get("snapshot").unwrap_or(&r))
    }

    /// Replaces `view` with a fresh snapshot; false (and an `error` status) on failure.
    /// The view is emitted only when it changed, or always with `force`.
    /// Notifications compare against `confirmed`, the previous snapshot; when it
    /// is None (first snapshot after subscribing) this one becomes the baseline.
    async fn resnapshot(
        &self,
        name: &str,
        socket: &Path,
        view: &mut Option<SessionView>,
        confirmed: &mut Option<SessionView>,
        force: bool,
    ) -> bool {
        match Self::snapshot(name, socket).await {
            Ok(new) => {
                if let Some(base) = confirmed.as_ref() {
                    self.notify_transitions(name, base, &new);
                }
                if force || view.as_ref() != Some(&new) {
                    self.emit_view(name, &new);
                }
                self.record_panes(name, &new, Some(&new));
                *confirmed = Some(new.clone());
                *view = Some(new);
                true
            }
            Err(e) => {
                self.emit_status(name, Status::Error, Some(e.to_string()));
                false
            }
        }
    }

    fn emit_view(&self, name: &str, view: &SessionView) {
        let payload = json!({"name": name, "view": view, "ptySize": self.pty_size_json(name)});
        lock(&self.last_view).insert(name.to_string(), payload.clone());
        self.emitter.emit(EV_VIEW, payload);
    }

    /// Updates the typed pane copy the task queue and memory watcher read; see
    /// [`snapshot_backed_panes`]. Bumps the watch only when it changed.
    fn record_panes(&self, name: &str, view: &SessionView, confirmed: Option<&SessionView>) {
        let panes = snapshot_backed_panes(view, confirmed);
        let changed = lock(&self.last_panes).insert(name.to_string(), panes.clone()).as_ref() != Some(&panes);
        if changed {
            self.bump_panes();
        }
    }

    /// herdr 0.8 replays its recent event history (about one event per 100 ms)
    /// to every new subscriber, with no marker. Until the first gap of
    /// `REPLAY_GAP` after subscribing, events are not applied and only schedule
    /// snapshots. Afterwards they apply, except focus; focus and notifications
    /// come only from snapshots.
    async fn run_stream(
        self: Arc<Self>,
        name: String,
        socket: PathBuf,
        mut rx: UnboundedReceiver<SubMsg>,
    ) {
        let mut view: Option<SessionView> = None;
        // Last snapshot: the baseline for agent status notifications.
        let mut confirmed: Option<SessionView> = None;
        let mut resync = Resync::default();
        let mut disconnected = false;
        let mut replay = ReplayWindow::closed();
        loop {
            let msg = match resync.at() {
                Some(at) => tokio::select! {
                    m = rx.recv() => m,
                    _ = tokio::time::sleep_until(at) => {
                        resync.clear();
                        self.resnapshot(&name, &socket, &mut view, &mut confirmed, false).await;
                        replay.touch(tokio::time::Instant::now());
                        continue;
                    }
                },
                None => rx.recv().await,
            };
            let Some(msg) = msg else { break };
            match msg {
                SubMsg::Connected => {
                    disconnected = false;
                    resync.clear();
                    // Status changes before this subscription are not notified.
                    confirmed = None;
                    if self.resnapshot(&name, &socket, &mut view, &mut confirmed, true).await {
                        self.emit_status(&name, Status::Running, None);
                    }
                    replay.open(tokio::time::Instant::now());
                }
                SubMsg::Disconnected => {
                    // A resync now would race the ping and could turn `stopped` into `error`.
                    disconnected = true;
                    resync.clear();
                    if call(&socket, "ping", json!({})).await.is_err() {
                        self.emit_status(&name, Status::Stopped, None);
                    }
                }
                SubMsg::Event(_) if disconnected => {}
                SubMsg::Event(ev) => {
                    let now = tokio::time::Instant::now();
                    if replay.holds(now) {
                        resync.request(now, RESYNC_DEBOUNCE);
                        continue;
                    }
                    let Some(v) = view.as_mut() else { continue };
                    let before = v.clone();
                    match v.apply(&ev) {
                        Applied::Updated => {
                            if *v == before {
                                continue;
                            }
                            // The snapshot confirms the change (and refreshes
                            // `state_change_seq`) before anything is notified.
                            if !status_transitions(&before, v).is_empty() {
                                resync.request(now, STATUS_RESYNC);
                            }
                            self.emit_view(&name, v);
                            self.record_panes(&name, v, confirmed.as_ref());
                        }
                        Applied::NeedsResync => resync.request(now, RESYNC_DEBOUNCE),
                        Applied::Ignored => {}
                    }
                }
            }
        }
    }

    // ---- notifications & focus ----

    fn notify_transitions(&self, name: &str, before: &SessionView, after: &SessionView) {
        for (pane_id, prev, next) in status_transitions(before, after) {
            let Some(kind) = notify::decide(prev, next) else { continue };
            let Some(pane) = after.panes.iter().find(|p| p.id == pane_id) else { continue };
            let (window_focused, pane_visible) = {
                let f = lock(&self.focus);
                let visible = f.active.as_deref() == Some(name)
                    && after.focused_tab_id.as_deref() == Some(pane.tab_id.as_str());
                (f.window_focused, visible)
            };
            if notify::suppress(window_focused, pane_visible) {
                continue;
            }
            let space = after
                .workspaces
                .iter()
                .find(|w| w.id == pane.workspace_id)
                .map(|w| w.label.clone())
                .unwrap_or_default();
            let desc = pane.title.clone().or_else(|| pane.agent.clone()).unwrap_or_else(|| pane.id.clone());
            let (title, body) = notify::notification_text(kind, name, &space, &desc);
            let target = FocusTarget {
                name: name.to_string(),
                workspace_id: pane.workspace_id.clone(),
                pane_id: pane.id.clone(),
            };
            let place = format!("{name} › {space}");
            // Sync is fine here: the append is one small file write, like the other stores
            // updated from this loop.
            self.notifier.notify(AgentNotice { target, kind, title, body, place });
        }
    }

    pub fn set_active_session(&self, name: Option<String>) {
        lock(&self.focus).active = name;
    }

    /// Notifiers without click actions record their target here.
    pub fn record_notified(&self, target: FocusTarget) {
        self.record_notified_at(target, Instant::now());
    }

    fn record_notified_at(&self, target: FocusTarget, at: Instant) {
        lock(&self.focus).last_notified = Some((target, at));
    }

    /// Tracks window focus; returns the last notified target when the window
    /// gains focus within 60 s of that notification (taken once).
    pub fn window_focus_changed(&self, focused: bool) -> Option<FocusTarget> {
        self.window_focus_changed_at(focused, Instant::now())
    }

    fn window_focus_changed_at(&self, focused: bool, now: Instant) -> Option<FocusTarget> {
        lock(&self.focus).window_focused = focused;
        if focused { self.app_activated_at(now) } else { None }
    }

    /// App activation without a focus change (macOS Reopen).
    pub fn app_activated(&self) -> Option<FocusTarget> {
        self.app_activated_at(Instant::now())
    }

    fn app_activated_at(&self, now: Instant) -> Option<FocusTarget> {
        let (target, at) = lock(&self.focus).last_notified.take()?;
        (now.saturating_duration_since(at) <= REFOCUS_WINDOW).then_some(target)
    }

    /// Emits `focus-target` and focuses the workspace, then the pane, in herdr.
    pub async fn focus_target(&self, target: FocusTarget) {
        self.emitter.emit(EV_FOCUS, json!(target));
        let Ok(socket) = self.socket_of(&target.name).await else { return };
        let _ = call(&socket, "workspace.focus", json!({"workspace_id": target.workspace_id})).await;
        let _ = call(&socket, "pane.focus", json!({"pane_id": target.pane_id})).await;
    }
}

#[cfg(all(test, unix))]
#[path = "registry_tests.rs"]
mod tests;
