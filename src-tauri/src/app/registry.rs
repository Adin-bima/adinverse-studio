use super::persist::{self, Persisted, STATE_FILE};
use crate::herdr::{
    HerdrBin, HerdrError, SubMsg, call, ensure_running, list_sessions, resolve_bin,
    spawn_subscription, validate_new_name,
};
#[cfg(all(test, unix))]
use crate::herdr::EventEnvelope;
use crate::herdr::SessionInfo;
use crate::model::{Applied, SessionView, status_transitions};
use crate::notify;
use crate::pty::{OnData, PtyHost};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::OnceCell;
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
    "worktree.create",
    "worktree.open",
    "worktree.remove",
];

pub const EV_VIEW: &str = "session-view";
pub const EV_STATUS: &str = "session-status";
pub const EV_FOCUS: &str = "focus-target";

const RESYNC_DEBOUNCE: Duration = Duration::from_millis(100);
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
    fn notify(&self, target: FocusTarget, title: String, body: String);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

pub struct Registry {
    bin: OnceCell<Result<HerdrBin, String>>,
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
    /// PTY size (cols, rows) last applied per session; the layout in a view
    /// describes this size.
    pty_sizes: Mutex<HashMap<String, (u16, u16)>>,
    save_lock: tokio::sync::Mutex<()>,
    focus: Mutex<FocusState>,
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
            bin: OnceCell::new_with(bin.map(Ok)),
            app_data,
            emitter,
            notifier,
            sessions: Mutex::new(HashMap::new()),
            sockets: Mutex::new(HashMap::new()),
            name_locks: Mutex::new(HashMap::new()),
            generations: Mutex::new(HashMap::new()),
            last_view: Mutex::new(HashMap::new()),
            last_status: Mutex::new(HashMap::new()),
            pty_sizes: Mutex::new(HashMap::new()),
            save_lock: tokio::sync::Mutex::new(()),
            focus: Mutex::new(FocusState { window_focused: true, ..Default::default() }),
        })
    }

    async fn bin(&self) -> Result<HerdrBin, String> {
        self.bin
            .get_or_init(|| async {
                tokio::task::spawn_blocking(|| resolve_bin().map_err(err))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            })
            .await
            .clone()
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
    async fn resnapshot(&self, name: &str, socket: &Path, view: &mut Option<SessionView>) -> bool {
        match Self::snapshot(name, socket).await {
            Ok(new) => {
                if let Some(old) = view.as_ref() {
                    self.notify_transitions(name, old, &new);
                }
                self.emit_view(name, &new);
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

    async fn run_stream(
        self: Arc<Self>,
        name: String,
        socket: PathBuf,
        mut rx: UnboundedReceiver<SubMsg>,
    ) {
        let mut view: Option<SessionView> = None;
        let mut resync_at: Option<tokio::time::Instant> = None;
        let mut disconnected = false;
        loop {
            let msg = match resync_at {
                Some(at) => tokio::select! {
                    m = rx.recv() => m,
                    _ = tokio::time::sleep_until(at) => {
                        resync_at = None;
                        self.resnapshot(&name, &socket, &mut view).await;
                        continue;
                    }
                },
                None => rx.recv().await,
            };
            let Some(msg) = msg else { break };
            match msg {
                SubMsg::Connected => {
                    disconnected = false;
                    resync_at = None;
                    if self.resnapshot(&name, &socket, &mut view).await {
                        self.emit_status(&name, Status::Running, None);
                    }
                }
                SubMsg::Disconnected => {
                    // A resync now would race the ping and could turn `stopped` into `error`.
                    disconnected = true;
                    resync_at = None;
                    if call(&socket, "ping", json!({})).await.is_err() {
                        self.emit_status(&name, Status::Stopped, None);
                    }
                }
                SubMsg::Event(_) if disconnected => {}
                SubMsg::Event(ev) => {
                    let Some(v) = view.as_mut() else { continue };
                    let before = v.clone();
                    match v.apply(&ev) {
                        Applied::Updated => {
                            let after = v.clone();
                            self.notify_transitions(&name, &before, &after);
                            self.emit_view(&name, &after);
                        }
                        Applied::NeedsResync => {
                            resync_at.get_or_insert_with(|| {
                                tokio::time::Instant::now() + RESYNC_DEBOUNCE
                            });
                        }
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
            self.notifier.notify(target, title, body);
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
