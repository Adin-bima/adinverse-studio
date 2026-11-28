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

/// Installs herdr when it is missing; the frontend calls it from the "not found" screen.
#[tauri::command]
pub async fn install_herdr(reg: Reg<'_>) -> Result<(), String> {
    reg.install_herdr().await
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

/// Folder suggestions while a path is typed (new-session form).
#[tauri::command]
pub async fn complete_dirs(input: String) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        crate::fs::complete::complete_dirs(&input, dirs::home_dir().as_deref(), 50)
    })
    .await
    .map_err(|e| e.to_string())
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

/// Result of a save the disk refused because the file changed since the edit began.
#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WriteOutcome {
    Saved,
    Conflict { disk: String },
}

/// Saves editor text over a file inside an allowed root; see `fs::write::write_file`.
#[tauri::command]
pub async fn fs_write(reg: Reg<'_>, root: String, rel: String, text: String, base: String, force: bool) -> Result<WriteOutcome, String> {
    let root = root_of(&reg, &root)?;
    let r = tokio::task::spawn_blocking(move || crate::fs::write::write_file(&root, &rel, &text, &base, force))
        .await
        .map_err(blocking_err)?;
    match r {
        Ok(()) => Ok(WriteOutcome::Saved),
        Err(crate::fs::write::WriteError::Conflict(disk)) => Ok(WriteOutcome::Conflict { disk }),
        Err(crate::fs::write::WriteError::Fs(e)) => Err(e.to_string().replace("gagal membaca", "gagal menyimpan")),
    }
}

/// Whether the project has its own Prettier for this file.
#[tauri::command]
pub async fn prettier_available(reg: Reg<'_>, root: String, rel: String) -> Result<bool, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || crate::fs::prettier::available(&root, &rel)).await.map_err(blocking_err)
}

/// Formats `text` as file `rel` with the project's Prettier, in the login shell's environment.
#[tauri::command]
pub async fn prettier_format(reg: Reg<'_>, root: String, rel: String, text: String) -> Result<String, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || {
        let env = crate::mcp::agents::login_env();
        crate::fs::prettier::format(&root, &rel, &text, &env)
    })
    .await
    .map_err(blocking_err)?
}

/// Size and mtime per path (null when not a file inside the root); at most `MAX_META` paths.
#[tauri::command]
pub async fn fs_meta(reg: Reg<'_>, root: String, rels: Vec<String>) -> Result<Vec<Option<crate::fs::read::FileMeta>>, String> {
    let root = root_of(&reg, &root)?;
    tokio::task::spawn_blocking(move || crate::fs::read::file_meta_many(&root, &rels))
        .await
        .map_err(blocking_err)
}

type Tables<'a> = State<'a, crate::fs::table::cache::TableCache>;

/// Root check and path resolution for the table commands, then `f` off the async runtime
/// (spreadsheets may wait up to 30 s for the sandboxed converter).
async fn with_table<T: Send + 'static>(
    reg: &Registry,
    tables: &crate::fs::table::cache::TableCache,
    root: &str,
    rel: String,
    f: impl FnOnce(&crate::fs::table::cache::TableCache, &std::path::Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let root = root_of(reg, root)?;
    let tables = tables.clone();
    tokio::task::spawn_blocking(move || {
        let path = crate::fs::safe::resolve(&root, &rel).map_err(|e| e.to_string())?;
        f(&tables, &path)
    })
    .await
    .map_err(blocking_err)?
}

#[tauri::command]
pub async fn table_open(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    sheet: usize,
) -> Result<crate::fs::table::cache::TableMeta, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| t.open(p, sheet)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_page(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    view: crate::fs::table::cache::ViewReq,
    row_offset: usize,
    row_limit: usize,
    col_offset: usize,
    col_limit: usize,
) -> Result<crate::fs::table::cache::Page, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| {
        t.page(p, &view, row_offset, row_limit, col_offset, col_limit)
    })
    .await
}

/// The viewer closed: release the cached handles of this file.
#[tauri::command]
pub async fn table_close(reg: Reg<'_>, tables: Tables<'_>, root: String, rel: String) -> Result<(), String> {
    with_table(&reg, &tables, &root, rel, move |t, p| {
        t.close(p);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn table_cell(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    sheet: usize,
    row: u32,
    col: usize,
) -> Result<crate::fs::table::cache::CellDetail, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| t.cell(p, sheet, row, col)).await
}

#[tauri::command]
pub async fn table_search(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    view: crate::fs::table::cache::ViewReq,
    query: String,
) -> Result<crate::fs::table::ops::SearchHits, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| t.search(p, &view, &query)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_copy(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    view: crate::fs::table::cache::ViewReq,
    row_from: usize,
    row_to: usize,
    col_from: usize,
    col_to: usize,
) -> Result<String, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| {
        t.copy(p, &view, (row_from, row_to), (col_from, col_to))
    })
    .await
}

#[tauri::command]
pub async fn table_origin_rows(
    reg: Reg<'_>,
    tables: Tables<'_>,
    root: String,
    rel: String,
    view: crate::fs::table::cache::ViewReq,
    from: usize,
    to: usize,
) -> Result<Vec<u32>, String> {
    with_table(&reg, &tables, &root, rel, move |t, p| t.origin_rows(p, &view, from, to)).await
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

#[tauri::command]
pub async fn inbox_list(inbox: State<'_, Arc<crate::inbox::Inbox>>) -> Result<crate::inbox::InboxFile, String> {
    let i = inbox.inner().clone();
    tauri::async_runtime::spawn_blocking(move || i.list()).await.map_err(|e| e.to_string())
}

/// `None` marks everything read; returns how many entries changed.
#[tauri::command]
pub async fn inbox_mark_read(
    inbox: State<'_, Arc<crate::inbox::Inbox>>,
    ids: Option<Vec<String>>,
) -> Result<usize, String> {
    let i = inbox.inner().clone();
    tauri::async_runtime::spawn_blocking(move || i.mark_read(ids))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Returns how many entries changed.
#[tauri::command]
pub async fn inbox_mark_unread(
    inbox: State<'_, Arc<crate::inbox::Inbox>>,
    ids: Vec<String>,
) -> Result<usize, String> {
    let i = inbox.inner().clone();
    tauri::async_runtime::spawn_blocking(move || i.mark_unread(ids))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Returns how many entries were removed.
#[tauri::command]
pub async fn inbox_delete(inbox: State<'_, Arc<crate::inbox::Inbox>>, ids: Vec<String>) -> Result<usize, String> {
    let i = inbox.inner().clone();
    tauri::async_runtime::spawn_blocking(move || i.delete(ids))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn inbox_clear(inbox: State<'_, Arc<crate::inbox::Inbox>>) -> Result<(), String> {
    let i = inbox.inner().clone();
    tauri::async_runtime::spawn_blocking(move || i.clear())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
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

/// Gate usage, holders and leases for the status bar (reads holder files: off the main thread).
#[tauri::command]
pub async fn gate_usage(gate: Gate<'_>) -> Result<crate::gate::GateUsageView, String> {
    gate_blocking(&gate, |g| Ok(g.usage_view())).await
}

#[tauri::command]
pub fn limits_get(gate: State<'_, Arc<crate::gate::GateService>>) -> crate::memory::Limits {
    gate.limits()
}

#[tauri::command]
pub async fn limits_set(gate: Gate<'_>, l: crate::memory::Limits) -> Result<(), String> {
    gate_blocking(&gate, move |g| g.set_limits(l)).await
}

/// Gate limits after a team save: heavy/browser slots and the assistant gates; every other
/// gate key stays as it was.
pub(crate) fn limits_with_team(
    mut l: crate::memory::Limits,
    s: &crate::studio::settings::TeamSettings,
    heavy: u8,
    browser: u8,
) -> crate::memory::Limits {
    l.heavy_slots = heavy;
    l.browser_slots = browser;
    crate::studio::settings::apply_to_limits(s, &mut l);
    l
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaRow {
    pub id: &'static str,
    pub label: &'static str,
    pub role: crate::studio::personas::Role,
    pub field: Option<&'static str>,
    pub senior: Option<&'static str>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSettingsView {
    pub settings: crate::studio::settings::TeamSettings,
    pub heavy_slots: u8,
    pub browser_slots: u8,
    pub total_mb: Option<u64>,
    pub nominal_gb: Option<u64>,
    pub suggested: crate::studio::settings::Preset,
    pub presets: std::collections::BTreeMap<String, crate::studio::settings::PresetValues>,
    pub config_dirs: Vec<crate::studio::config_dirs::ConfigDir>,
    pub personas: Vec<PersonaRow>,
}

type Studio<'a> = State<'a, Arc<crate::studio::state::StudioSettings>>;

fn team_view(studio: &crate::studio::state::StudioSettings, limits: &crate::memory::Limits) -> Result<TeamSettingsView, String> {
    use crate::studio::settings::{Preset, preset_for_ram, preset_values, nominal_gb};
    let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
    let settings = studio.get();
    let total_mb = studio.total_mb();
    let config_dirs = crate::studio::config_dirs::detect_config_dirs(
        &home,
        &crate::studio::config_dirs::env_config_dirs(),
        &settings.config_dirs,
    );
    Ok(TeamSettingsView {
        settings,
        heavy_slots: limits.heavy_slots,
        browser_slots: limits.browser_slots,
        total_mb,
        nominal_gb: total_mb.map(nominal_gb),
        suggested: total_mb.map_or(Preset::Sedang, preset_for_ram),
        presets: [("ringan", Preset::Ringan), ("sedang", Preset::Sedang), ("kuat", Preset::Kuat)]
            .into_iter()
            .map(|(k, p)| (k.to_string(), preset_values(p)))
            .collect(),
        config_dirs,
        personas: crate::studio::personas::PERSONAS
            .iter()
            .map(|p| PersonaRow { id: p.id, label: p.label, role: p.role, field: p.field, senior: p.senior })
            .collect(),
    })
}

#[tauri::command]
pub async fn team_settings_get(studio: Studio<'_>, gate: Gate<'_>) -> Result<TeamSettingsView, String> {
    let (st, limits) = (studio.inner().clone(), gate.limits());
    // Detecting config dirs reads the login environment (spawns the shell).
    tokio::task::spawn_blocking(move || team_view(&st, &limits)).await.map_err(|e| e.to_string())?
}

/// Validates everything first (nothing is written on error), then saves `team.json` and
/// limits and installs or cleans the selected config dirs.
#[tauri::command]
pub async fn team_settings_save(
    studio: Studio<'_>,
    gate: Gate<'_>,
    mut settings: crate::studio::settings::TeamSettings,
    heavy_slots: u8,
    browser_slots: u8,
) -> Result<crate::studio::apply::InstallReport, String> {
    let (st, g) = (studio.inner().clone(), gate.inner().clone());
    tokio::task::spawn_blocking(move || -> Result<_, String> {
        crate::studio::layer::normalize_project_keys(&mut settings)?;
        settings.validate()?;
        let next = limits_with_team(g.limits(), &settings, heavy_slots, browser_slots);
        // Bounds are checked again inside `set_limits`; checking here keeps a bad slot count
        // from leaving team.json half written.
        next.validate(st.total_mb())?;
        // team.json first: if it fails, limits.json stays untouched.
        st.save(settings.clone())?;
        g.set_limits(next)?;
        let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
        let dirs = crate::studio::config_dirs::detect_config_dirs(
            &home,
            &crate::studio::config_dirs::env_config_dirs(),
            &settings.config_dirs,
        );
        let (cli, mcp_err) = match crate::mcp::mcp_command_path() {
            Ok(c) => (c.path, None),
            Err(e) => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                (exe.with_file_name(if cfg!(windows) { "adinverse-studio-cli.exe" } else { "adinverse-studio-cli" }), Some(e))
            }
        };
        let runner = crate::mcp::agents::SystemRunner::new(home.clone());
        let ctx = crate::mcp::agents::Ctx::new(
            home.clone(),
            &runner,
            cli.clone(),
            std::time::Instant::now() + crate::mcp::agents::APPLY_TIMEOUT,
        );
        let mcp = |dir: &std::path::Path, install: bool| match &mcp_err {
            Some(e) => Err(e.clone()),
            None => crate::mcp::agents::apply_claude_in_dir(dir, &ctx, install),
        };
        Ok(crate::studio::apply::apply_all(&home, &cli, &settings, &dirs, &mcp))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCheck {
    pub path: Option<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// An empty or missing `path` searches from `repo`; no file found gives `path: None`.
pub(crate) fn studio_check_for(
    repo: &std::path::Path,
    path: Option<&str>,
    s: &crate::studio::settings::TeamSettings,
) -> Result<StudioCheck, String> {
    use crate::studio::layer;
    let layer = match path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            let p = std::path::Path::new(p);
            if !p.is_absolute() {
                return Err("Path project harus absolut".into());
            }
            if !p.is_file() {
                return Err(format!("{} bukan file", p.display()));
            }
            Some(layer::load_file(p))
        }
        None => layer::load_layer(repo, s),
    };
    Ok(match layer {
        Some(l) => StudioCheck { path: Some(l.path.display().to_string()), errors: l.errors, warnings: l.warnings },
        None => StudioCheck { path: None, errors: Vec::new(), warnings: Vec::new() },
    })
}

#[tauri::command]
pub async fn studio_check(studio: Studio<'_>, repo: String, path: Option<String>) -> Result<StudioCheck, String> {
    let s = studio.get();
    tokio::task::spawn_blocking(move || studio_check_for(std::path::Path::new(repo.trim()), path.as_deref(), &s))
        .await
        .map_err(|e| e.to_string())?
}

type Teams<'a> = State<'a, Arc<crate::team::service::TeamService>>;

#[tauri::command]
pub fn teams_list(t: Teams<'_>) -> crate::team::model::TeamsFile {
    t.view()
}

#[tauri::command]
pub async fn team_create(t: Teams<'_>, req: crate::team::service::NewTeam) -> Result<crate::team::model::Team, String> {
    t.inner().clone().create_team(req).await
}

#[tauri::command]
pub async fn team_close(t: Teams<'_>, session: String, name: String) -> Result<(), String> {
    t.inner().clone().close_team(&session, &name).await
}

#[tauri::command]
pub async fn team_set_mode(
    t: Teams<'_>,
    session: String,
    name: String,
    mode: crate::team::model::TeamMode,
    scope: Option<crate::team::auto::scope::ScopeReq>,
) -> Result<crate::team::auto::service::ModeResult, String> {
    t.inner().clone().set_mode(&session, &name, mode, scope).await
}

#[tauri::command]
pub async fn team_pause(t: Teams<'_>, session: String, name: String) -> Result<crate::team::model::Team, String> {
    t.inner().clone().pause(&session, &name).await
}

#[tauri::command]
pub async fn team_resume(t: Teams<'_>, session: String, name: String) -> Result<crate::team::model::Team, String> {
    t.inner().clone().resume(&session, &name).await
}

#[tauri::command]
pub fn approvals_list(t: Teams<'_>) -> Vec<crate::team::auto::approvals::ApprovalEntry> {
    t.approvals()
}

#[tauri::command]
pub async fn approval_decide(t: Teams<'_>, id: String, approve: bool, reason: Option<String>) -> Result<(), String> {
    t.inner().clone().decide(&id, approve, reason).await
}

#[tauri::command]
pub async fn approval_decide_team(t: Teams<'_>, session: String, team: String, approve: bool) -> Result<usize, String> {
    t.inner().clone().decide_team(&session, &team, approve).await
}

/// Off the async runtime: reads STUDIO.md and the Makefile.
#[tauri::command]
pub async fn team_auto_check(t: Teams<'_>, cwd: String) -> Result<crate::team::auto::service::AutoCheck, String> {
    let t = t.inner().clone();
    tokio::task::spawn_blocking(move || t.auto_check(&cwd)).await.map_err(|e| e.to_string())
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

#[tauri::command]
pub async fn mcp_agents_detect() -> Result<crate::mcp::McpAgents, String> {
    tokio::task::spawn_blocking(crate::mcp::detect_agents).await.map_err(blocking_err)?
}

#[tauri::command]
pub async fn mcp_agents_apply(
    changes: Vec<crate::mcp::agents::Change>,
) -> Result<Vec<crate::mcp::agents::ChangeResult>, String> {
    tokio::task::spawn_blocking(move || crate::mcp::apply_agents(&changes)).await.map_err(blocking_err)?
}

/// Restarts the app; herdr sessions and their agents keep running.
#[tauri::command]
pub async fn app_restart(app: tauri::AppHandle, reg: Reg<'_>) -> Result<(), String> {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(3), reg.detach_all()).await;
    super::render::clear_ours();
    app.restart()
}

#[tauri::command]
pub fn autostart_get(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn autostart_set(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let mgr = app.autolaunch();
    if enabled { mgr.enable() } else { mgr.disable() }.map_err(|e| e.to_string())?;
    mgr.is_enabled().map_err(|e| e.to_string())
}

/// Turns WebKitGTK's animated wheel scrolling on or off at once; a no-op off Linux.
#[tauri::command]
pub fn set_smooth_scroll(app: tauri::AppHandle, enabled: bool) {
    super::smooth_scroll::apply(&app, enabled);
}

/// Keeps the tray's render mode radio in step with the settings dialog.
#[tauri::command]
pub fn tray_render_mode(app: tauri::AppHandle, mode: String) {
    super::tray::set_render_checked(&app, super::render::RenderMode::parse(&mode));
}

#[cfg(test)]
mod team_tests {
    use super::*;
    use crate::memory::Limits;
    use crate::studio::settings::TeamSettings;

    #[test]
    fn limits_with_team_fills_slots_and_keeps_other_gates() {
        let mut l = Limits::default();
        l.gate_slots.insert("docker".into(), 1);
        l.gate_slots.insert("assistant:fe".into(), 9);
        let mut s = TeamSettings::default_for(None);
        s.assistant_limits.insert("fe".into(), 4);
        s.total_assistants = 7;
        let got = limits_with_team(l, &s, 3, 5);
        assert_eq!((got.heavy_slots, got.browser_slots), (3, 5));
        assert_eq!(got.gate_slots["assistant:fe"], 4);
        assert_eq!(got.gate_slots["assistant:total"], 7);
        assert_eq!(got.gate_slots["docker"], 1);
        assert_eq!(got.ok_mb, Limits::default().ok_mb);
    }

    #[test]
    fn studio_check_reads_explicit_path_and_reports_missing() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("STUDIO.md");
        std::fs::write(&f, "---\nversion: 1\n---\n## Definisi selesai\nok\n").unwrap();
        let s = TeamSettings::default();
        let r = studio_check_for(d.path(), Some(f.to_str().unwrap()), &s).unwrap();
        assert_eq!(r.path.as_deref(), Some(f.to_str().unwrap()));
        assert!(r.errors.is_empty());
        let miss = d.path().join("nope.md");
        assert!(studio_check_for(d.path(), Some(miss.to_str().unwrap()), &s).is_err());
        assert!(studio_check_for(d.path(), Some("relatif/STUDIO.md"), &s).is_err());
    }
}
