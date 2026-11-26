use super::paths::{allowed_all, allowed_path};
use super::persist::Persisted;
use super::registry::Registry;
use crate::git::HeadWatch;
use crate::reminders::{self, scheduler::ReminderService, store::Reminder, when::parse_when};
use crate::herdr::SessionInfo;
use serde_json::Value;
use std::sync::Arc;
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

type Reg<'a> = State<'a, Arc<Registry>>;

#[tauri::command]
pub async fn list_sessions(reg: Reg<'_>) -> Result<Vec<SessionInfo>, String> {
    reg.list_sessions().await
}

#[tauri::command]
pub async fn load_persisted(reg: Reg<'_>) -> Result<Persisted, String> {
    Ok(reg.load_persisted().await)
}

#[tauri::command]
pub async fn save_persisted(reg: Reg<'_>, p: Persisted) -> Result<(), String> {
    reg.save_persisted(p).await
}

#[tauri::command]
pub async fn attach(
    reg: Reg<'_>,
    name: String,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let sink = Box::new(move |bytes: Vec<u8>| {
        let _ = on_data.send(InvokeResponseBody::Raw(bytes));
    });
    reg.inner().attach(&name, cols, rows, sink).await
}

#[tauri::command]
pub async fn detach(reg: Reg<'_>, name: String) -> Result<(), String> {
    reg.detach(&name).await;
    Ok(())
}

#[tauri::command]
pub async fn create_session(reg: Reg<'_>, name: String, cwd: String) -> Result<(), String> {
    reg.create_session(&name, &cwd).await
}

#[tauri::command]
pub async fn stop_session(reg: Reg<'_>, name: String) -> Result<(), String> {
    reg.stop_session(&name).await
}

#[tauri::command]
pub async fn pty_write(reg: Reg<'_>, name: String, data: String) -> Result<(), String> {
    reg.pty_write(&name, data).await
}

#[tauri::command]
pub async fn pty_resize(reg: Reg<'_>, name: String, cols: u16, rows: u16) -> Result<(), String> {
    reg.pty_resize(&name, cols, rows)
}

#[tauri::command]
pub async fn herdr_call(
    reg: Reg<'_>,
    name: String,
    method: String,
    params: Value,
) -> Result<Value, String> {
    reg.herdr_call(&name, &method, params).await
}

#[tauri::command]
pub async fn set_active_session(reg: Reg<'_>, name: Option<String>) -> Result<(), String> {
    reg.set_active_session(name);
    Ok(())
}

/// Branch of a checkout the GUI shows; other paths are rejected.
#[tauri::command]
pub async fn git_branch(reg: Reg<'_>, path: String) -> Result<Option<String>, String> {
    let real = allowed_path(std::path::Path::new(&path), &reg.known_paths())?;
    Ok(crate::git::current_branch(&real).await)
}

/// Dirty state of a checkout the GUI shows; other paths are rejected.
#[tauri::command]
pub async fn git_dirty(reg: Reg<'_>, path: String) -> Result<bool, String> {
    let real = allowed_path(std::path::Path::new(&path), &reg.known_paths())?;
    crate::git::is_dirty(&real).await
}

/// Replaces the watched checkouts; a HEAD change emits `branch-changed`.
/// Every existing path must be one the GUI shows, or nothing changes; a folder
/// already gone (a removed worktree still in the view) has no HEAD to watch.
#[tauri::command]
pub async fn watch_heads(
    heads: State<'_, Option<HeadWatch>>,
    reg: Reg<'_>,
    paths: Vec<String>,
) -> Result<(), String> {
    let heads = heads.inner().as_ref().ok_or("pemantau file tidak tersedia")?;
    let paths: Vec<String> = paths.into_iter().filter(|p| std::path::Path::new(p).exists()).collect();
    allowed_all(&paths, &reg.known_paths())?;
    heads.set(&paths);
    Ok(())
}

/// Opens a known space folder (or something inside it) with the default application.
#[tauri::command]
pub async fn open_path(app: tauri::AppHandle, reg: Reg<'_>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let real = allowed_path(std::path::Path::new(&path), &reg.known_paths())?;
    app.opener().open_path(real.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Shows a known space folder (or something inside it) in the file manager.
#[tauri::command]
pub async fn reveal_path(app: tauri::AppHandle, reg: Reg<'_>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let real = allowed_path(std::path::Path::new(&path), &reg.known_paths())?;
    app.opener().reveal_item_in_dir(real).map_err(|e| e.to_string())
}

fn blocking_err(e: tokio::task::JoinError) -> String {
    e.to_string()
}

fn root_of(reg: &Registry, root: &str) -> Result<std::path::PathBuf, String> {
    super::paths::allowed_root(reg, root).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fs_list_dir(
    reg: Reg<'_>,
    root: String,
    rel: String,
    show_ignored: bool,
) -> Result<Vec<crate::fs::tree::Entry>, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || crate::fs::tree::list_dir(&root, &rel, show_ignored))
        .await
        .map_err(blocking_err)?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fs_git_status(
    reg: Reg<'_>,
    root: String,
) -> Result<std::collections::HashMap<String, crate::fs::gitstatus::GitMark>, String> {
    let root = root_of(&reg, &root)?;
    Ok(crate::fs::gitstatus::status(&root).await)
}

#[tauri::command]
pub async fn fs_read(reg: Reg<'_>, root: String, rel: String) -> Result<crate::fs::read::FileContent, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || crate::fs::read::read_file(&root, &rel))
        .await
        .map_err(blocking_err)?
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct FileList {
    pub files: Vec<String>,
    pub truncated: bool,
}

#[tauri::command]
pub async fn fs_list_files(reg: Reg<'_>, root: String) -> Result<FileList, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || {
        let (files, truncated) = crate::fs::tree::list_files(&root, 50_000);
        FileList { files, truncated }
    })
    .await
    .map_err(blocking_err)
}

#[tauri::command]
pub async fn fs_watch_clear(reg: Reg<'_>, token: u64) -> Result<(), String> {
    let reg = reg.inner().clone();
    tokio::task::spawn_blocking(move || reg.fs_watch_clear(token)).await.map_err(blocking_err)
}

#[tauri::command]
pub async fn fs_watch_set(
    reg: Reg<'_>,
    root: String,
    files: Vec<String>,
    dirs: Vec<String>,
) -> Result<super::registry::WatchSet, String> {
    let reg = reg.inner().clone();
    tokio::task::spawn_blocking(move || reg.fs_watch_set(&root, files, dirs))
        .await
        .map_err(blocking_err)?
}

/// Resolves `rel` under an allowed root: the same checks `fs_read` makes.
fn target_of(reg: &Registry, root: &str, rel: &str) -> Result<std::path::PathBuf, String> {
    let root = root_of(reg, root)?;
    crate::fs::safe::resolve(&root, rel).map_err(|e| e.to_string())
}

/// "file", "dir" or an error; lets the UI check a path found in terminal text before opening it.
#[tauri::command]
pub async fn fs_stat(reg: Reg<'_>, root: String, rel: String) -> Result<&'static str, String> {
    let p = target_of(&reg, &root, &rel)?;
    tokio::task::spawn_blocking(move || if p.is_file() { "file" } else if p.is_dir() { "dir" } else { "other" })
        .await
        .map_err(blocking_err)
}

/// The user's GUI editor from `$VISUAL`/`$EDITOR`; never the OS default application.
#[tauri::command]
pub async fn fs_open_external(reg: Reg<'_>, root: String, rel: String) -> Result<(), String> {
    let p = crate::fs::external::plain_path(&target_of(&reg, &root, &rel)?);
    tokio::task::spawn_blocking(move || crate::fs::external::open_in_editor(&p))
        .await
        .map_err(blocking_err)?
}

/// The OS default application for the file.
#[tauri::command]
pub async fn fs_open_default(reg: Reg<'_>, root: String, rel: String) -> Result<(), String> {
    let p = crate::fs::external::plain_path(&target_of(&reg, &root, &rel)?);
    tokio::task::spawn_blocking(move || {
        if crate::fs::external::launch_blocked(&p) {
            return Err(crate::fs::external::BLOCKED.to_string());
        }
        tauri_plugin_opener::open_path(&p, None::<&str>).map_err(|e| e.to_string())
    })
        .await
        .map_err(blocking_err)?
}

#[tauri::command]
pub async fn fs_reveal(reg: Reg<'_>, root: String, rel: String) -> Result<(), String> {
    let p = crate::fs::external::plain_path(&target_of(&reg, &root, &rel)?);
    tokio::task::spawn_blocking(move || tauri_plugin_opener::reveal_item_in_dir(&p).map_err(|e| e.to_string()))
        .await
        .map_err(blocking_err)?
}

type Svc<'a> = State<'a, Arc<ReminderService>>;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn found(ok: bool, id: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(reminders::not_found_message(id)) }
}

/// Runs a locked-file operation off the async runtime.
async fn blocking<T: Send + 'static>(
    svc: &Svc<'_>,
    f: impl FnOnce(&ReminderService) -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let svc = svc.inner().clone();
    tokio::task::spawn_blocking(move || f(&svc))
        .await
        .map_err(|e| e.to_string())?
        .map_err(io)
}

#[tauri::command]
pub async fn reminders_list(svc: Svc<'_>) -> Result<Vec<Reminder>, String> {
    blocking(&svc, |s| s.list()).await
}

#[tauri::command]
pub async fn reminder_add(
    svc: Svc<'_>,
    at: String,
    message: String,
    title: Option<String>,
) -> Result<Reminder, String> {
    let at = parse_when(&at, svc.now())?;
    blocking(&svc, move |s| s.add(at, message, title, Default::default())).await
}

#[tauri::command]
pub async fn reminder_cancel(svc: Svc<'_>, id: String) -> Result<(), String> {
    let i = id.clone();
    found(blocking(&svc, move |s| s.cancel(&i)).await?, &id)
}

#[tauri::command]
pub async fn reminder_snooze(svc: Svc<'_>, id: String, minutes: u32) -> Result<(), String> {
    let i = id.clone();
    found(blocking(&svc, move |s| s.snooze(&i, minutes)).await?, &id)
}

#[tauri::command]
pub async fn reminder_complete(svc: Svc<'_>, id: String) -> Result<(), String> {
    let i = id.clone();
    found(blocking(&svc, move |s| s.complete(&i)).await?, &id)
}

#[tauri::command]
pub async fn reminder_reschedule(svc: Svc<'_>, id: String, at: String) -> Result<(), String> {
    let at = parse_when(&at, svc.now())?;
    let i = id.clone();
    found(blocking(&svc, move |s| s.reschedule(&i, at)).await?, &id)
}

#[tauri::command]
pub fn memory_status(watch: State<'_, crate::memory::MemoryWatch>) -> crate::memory::MemoryStatus {
    watch.status()
}

/// `"hold"`, `"override"` or `{"raise": Limits}` from the "Batas tercapai" dialog.
#[derive(Debug, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LimitAnswerArg {
    Hold,
    Override,
    Raise(crate::memory::Limits),
}

impl From<LimitAnswerArg> for crate::gate::LimitAnswer {
    fn from(a: LimitAnswerArg) -> Self {
        match a {
            LimitAnswerArg::Hold => Self::Hold,
            LimitAnswerArg::Override => Self::OverrideOnce,
            LimitAnswerArg::Raise(l) => Self::RaiseLimits(l),
        }
    }
}

type Gate<'a> = State<'a, Arc<crate::gate::GateService>>;

/// Off the async runtime and the main thread: a raise writes `limits.json` (locked, fsync).
async fn gate_blocking<T: Send + 'static>(
    gate: &Gate<'_>,
    f: impl FnOnce(&Arc<crate::gate::GateService>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let g = gate.inner().clone();
    tokio::task::spawn_blocking(move || f(&g)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn limit_answer(gate: Gate<'_>, waiter_id: String, answer: LimitAnswerArg) -> Result<(), String> {
    gate_blocking(&gate, move |g| g.answer(&waiter_id, answer.into())).await
}

/// Heavy slots in use and who holds them (reads small holder files: off the main thread).
#[tauri::command]
pub async fn heavy_slots(gate: Gate<'_>) -> Result<Vec<crate::gate::SlotHolder>, String> {
    gate_blocking(&gate, |g| Ok(g.slot_holders())).await
}

#[tauri::command]
pub fn limits_get(gate: State<'_, Arc<crate::gate::GateService>>) -> crate::memory::Limits {
    gate.limits()
}

#[tauri::command]
pub async fn limits_set(gate: Gate<'_>, l: crate::memory::Limits) -> Result<(), String> {
    gate_blocking(&gate, move |g| g.set_limits(l)).await
}

type Queue<'a> = State<'a, Arc<crate::queue::scheduler::QueueService>>;

/// Off the async runtime: the queue file is locked while it is read or written.
async fn queue_blocking<T: Send + 'static>(
    q: &Queue<'_>,
    f: impl FnOnce(&crate::queue::scheduler::QueueService) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let q = q.inner().clone();
    tokio::task::spawn_blocking(move || f(&q)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn queue_list(q: Queue<'_>) -> Result<crate::queue::scheduler::QueueView, String> {
    queue_blocking(&q, |q| Ok(q.view())).await
}

#[tauri::command]
pub async fn queue_add(
    reg: Reg<'_>,
    q: Queue<'_>,
    mut spec: crate::queue::TaskSpec,
) -> Result<crate::queue::QueuedTask, String> {
    // From the window only folders herdr shows; the CLI and MCP check their own callers.
    spec.cwd = allowed_path(std::path::Path::new(spec.cwd.trim()), &reg.known_paths())?
        .to_string_lossy()
        .into_owned();
    queue_blocking(&q, move |q| q.add(spec).map(|(t, _)| t)).await
}

#[tauri::command]
pub async fn queue_cancel(q: Queue<'_>, id: String) -> Result<(), String> {
    queue_blocking(&q, move |q| q.cancel(&id)).await
}

#[tauri::command]
pub async fn queue_pause(q: Queue<'_>, paused: bool) -> Result<(), String> {
    queue_blocking(&q, move |q| q.set_paused(paused)).await
}

#[cfg(test)]
mod limit_tests {
    use super::*;

    #[test]
    fn answer_wire_forms() {
        let a: LimitAnswerArg = serde_json::from_str("\"hold\"").unwrap();
        assert_eq!(a, LimitAnswerArg::Hold);
        let a: LimitAnswerArg = serde_json::from_str("\"override\"").unwrap();
        assert_eq!(a, LimitAnswerArg::Override);
        let a: LimitAnswerArg = serde_json::from_str("{\"raise\":{\"heavySlots\":3}}").unwrap();
        let LimitAnswerArg::Raise(l) = a else { panic!() };
        assert_eq!(l.heavy_slots, 3);
        assert_eq!(l.ok_mb, 8192);
    }
}

/// What the window shows (`visible`, `queuePanel`, `memoryTip`), so the memory sampler can
/// skip work nobody sees.
#[tauri::command]
pub fn ui_state(ui: State<'_, Arc<crate::memory::UiActivity>>, key: String, on: bool) -> Result<(), String> {
    use crate::memory::sampler::UiDetail;
    match key.as_str() {
        "visible" => ui.set_visible(on),
        "queuePanel" => ui.set_detail(UiDetail::QueuePanel, on),
        "memoryTip" => ui.set_detail(UiDetail::MemoryTip, on),
        _ => return Err(format!("ui_state: kunci tidak dikenal {key}")),
    }
    Ok(())
}
