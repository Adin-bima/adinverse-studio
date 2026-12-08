//! MCP tool logic: reminders, notifications and the memory gate. Independent of the stdio protocol so it
//! can be tested directly.

use crate::cli::heavy::{LocalSampler, fake_avail, FAKE_AVAIL_ENV};
use crate::control::{self, Reply, Request};
use crate::gate::lease::{IdKind, LeaseHolder, LeaseInfo, LeaseKind};
use crate::gate::{Decision, GateName, GateState, Need, decide, reason_text, service::MAX_CAPACITY_WAIT_S};
use crate::memory::{LimitsCache, Sample};
use crate::queue::{self, QueuedTask, TaskSpec, TaskState};
use crate::reminders::store::{Origin, Reminder};
use crate::reminders::{self, REMINDERS_FILE, when};
use chrono::Local;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Environment of one MCP process. `origin` comes from the env of the agent pane that
/// spawned it.
pub struct McpCtx {
    pub data_dir: PathBuf,
    pub control: String,
    pub origin: Origin,
    /// Debug builds: `HERDR_SHELL_FAKE_AVAIL_MB` for the local (no GUI) sample.
    pub fake_avail_mb: Option<u64>,
    /// Working folder of the agent that started this server: default `cwd` for `queue_task`.
    pub cwd: Option<String>,
}

impl McpCtx {
    pub fn from_process() -> Result<Self, String> {
        let data_dir = control::cli_data_dir().ok_or("folder data aplikasi tidak ditemukan")?;
        let _ = control::ensure_private_dir(&data_dir);
        let control = control::control_name(&data_dir, &control::current_user());
        let env = std::env::vars().collect();
        let fake_avail_mb = fake_avail(std::env::var(FAKE_AVAIL_ENV).ok().as_deref());
        let cwd = std::env::current_dir().ok().map(|d| d.to_string_lossy().into_owned());
        Ok(Self { data_dir, control, origin: reminders::store::origin_from_env(&env), fake_avail_mb, cwd })
    }

    fn reminders_path(&self) -> PathBuf {
        self.data_dir.join(REMINDERS_FILE)
    }
}

#[derive(Debug, Deserialize)]
pub struct RemindInput {
    pub message: String,
    pub at: String,
    pub title: Option<String>,
}

/// One request to the GUI; `None` when it is not running.
async fn ask_gui(ctx: &McpCtx, req: Request) -> Option<Result<Reply, String>> {
    let mut conn = control::connect(&ctx.control).await?;
    Some(control::request(&mut conn, &req).await)
}

/// Like `ask_gui`, but a GUI without a running queue counts as no GUI: the file is used.
async fn ask_queue(ctx: &McpCtx, req: Request) -> Option<Result<Reply, String>> {
    match ask_gui(ctx, req).await {
        Some(Ok(Reply::Error { message })) if message == queue::NOT_RUNNING_MESSAGE => None,
        other => other,
    }
}

pub(super) fn unexpected(reply: Reply) -> String {
    match reply {
        Reply::Error { message } | Reply::Denied { reason: message } => message,
        other => format!("balasan tidak terduga: {other:?}"),
    }
}

fn io_err(e: std::io::Error) -> String {
    format!("gagal membaca/menulis {REMINDERS_FILE}: {e}")
}

fn reminder_json(r: &Reminder) -> Value {
    json!({
        "id": r.id,
        "at": r.at.to_rfc3339(),
        "atText": when::format_id(&r.at),
        "message": r.message,
        "title": r.title,
    })
}

pub async fn remind(input: RemindInput, ctx: &McpCtx) -> Result<Value, String> {
    if input.message.trim().is_empty() {
        return Err("pesan tidak boleh kosong".into());
    }
    let now = Local::now();
    let at = when::parse_when(&input.at, now)?;
    let req = Request::Remind {
        at,
        message: input.message.clone(),
        title: input.title.clone(),
        origin: ctx.origin.clone(),
    };
    let r = match ask_gui(ctx, req).await {
        Some(Ok(Reply::Reminder(r))) => r,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => reminders::schedule_in_file(
            &ctx.reminders_path(),
            at,
            input.message,
            input.title,
            ctx.origin.clone(),
            now,
        )
        .map_err(io_err)?,
    };
    Ok(reminder_json(&r))
}

pub async fn list_reminders(ctx: &McpCtx) -> Result<Value, String> {
    let list = match ask_gui(ctx, Request::ListReminders).await {
        Some(Ok(Reply::Reminders(v))) => v,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => reminders::active_in_file(&ctx.reminders_path()).map_err(io_err)?,
    };
    Ok(json!({ "reminders": list.iter().map(reminder_json).collect::<Vec<_>>() }))
}

pub async fn cancel_reminder(id: String, ctx: &McpCtx) -> Result<Value, String> {
    let found = match ask_gui(ctx, Request::CancelReminder { id: id.clone() }).await {
        Some(Ok(Reply::Ok)) => true,
        Some(Ok(Reply::Error { message })) if message == reminders::not_found_message(&id) => false,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => reminders::cancel_in_file(&ctx.reminders_path(), &id).map_err(io_err)?,
    };
    if found {
        Ok(json!({ "id": id, "cancelled": true }))
    } else {
        Err(reminders::not_found_message(&id))
    }
}

/// The same title at most once per this interval.
const NOTIFY_SAME_TITLE: Duration = Duration::from_secs(5);
/// At most this many notifications per minute from one MCP server.
const NOTIFY_PER_MINUTE: usize = 12;

/// Keeps a looping agent from flooding the desktop with notifications.
struct NotifyThrottle {
    sent: VecDeque<(Instant, String)>,
}

impl NotifyThrottle {
    const fn new() -> Self {
        Self { sent: VecDeque::new() }
    }

    fn allow(&mut self, title: &str, now: Instant) -> Result<(), String> {
        let minute = Duration::from_secs(60);
        while self.sent.front().is_some_and(|(t, _)| now.saturating_duration_since(*t) >= minute) {
            self.sent.pop_front();
        }
        if self.sent.iter().any(|(t, x)| x == title && now.saturating_duration_since(*t) < NOTIFY_SAME_TITLE) {
            return Err("notifikasi dengan judul sama baru saja dikirim; tunggu 5 detik".into());
        }
        if self.sent.len() >= NOTIFY_PER_MINUTE {
            return Err(format!("terlalu banyak notifikasi (maks {NOTIFY_PER_MINUTE} per menit)"));
        }
        self.sent.push_back((now, title.to_string()));
        Ok(())
    }
}

static NOTIFY_THROTTLE: Mutex<NotifyThrottle> = Mutex::new(NotifyThrottle::new());

pub async fn notify(title: String, body: Option<String>, ctx: &McpCtx) -> Result<Value, String> {
    if title.trim().is_empty() {
        return Err("judul tidak boleh kosong".into());
    }
    NOTIFY_THROTTLE.lock().unwrap_or_else(|p| p.into_inner()).allow(&title, Instant::now())?;
    match ask_gui(ctx, Request::Notify { title: title.clone(), body: body.clone() }).await {
        Some(Ok(Reply::Ok)) => return Ok(json!({ "sent": true })),
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => {}
    }
    notify_direct(title, body.unwrap_or_default()).await?;
    Ok(json!({ "sent": true }))
}

#[cfg(target_os = "linux")]
async fn notify_direct(title: String, body: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        notify_rust::Notification::new()
            .appname("adinverse-studio")
            .summary(&title)
            .body(&body)
            .show()
            .map(|_| ())
            .map_err(|e| format!("gagal mengirim notifikasi: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(target_os = "linux"))]
async fn notify_direct(_title: String, _body: String) -> Result<(), String> {
    Err("GUI tidak jalan; notifikasi butuh Adinverse Studio terbuka".into())
}

/// GB with one decimal as a JSON number.
fn gb1(mb: u64) -> f64 {
    (mb as f64 / 1024.0 * 10.0).round() / 10.0
}

fn memory_json(s: &Sample) -> Value {
    json!({
        "level": s.level,
        "availGb": gb1(s.avail_mb),
        "swapFreeGb": gb1(s.swap_free_mb),
        "sessions": s.sessions.iter().map(|x| json!({ "session": x.session, "rssGb": gb1(x.rss_mb) })).collect::<Vec<_>>(),
    })
}

/// Konfigurasi tim: dari GUI bila berjalan, selain itu dihitung lokal (tanpa identitas tim).
pub async fn team_config(ctx: &McpCtx) -> Result<Value, String> {
    let cwd = ctx.cwd.clone().ok_or("folder kerja tidak diketahui")?;
    let holder = LeaseHolder::from_origin(&ctx.origin).ok();
    if let Some(Ok(Reply::Json(v))) = ask_gui(ctx, Request::TeamConfig { cwd: cwd.clone(), holder }).await {
        return Ok(v);
    }
    let dir = ctx.data_dir.clone();
    tokio::task::spawn_blocking(move || {
        let settings = crate::studio::settings::load(&dir, None);
        let limits = crate::memory::Limits::load(&dir);
        let layer = crate::studio::layer::load_layer(std::path::Path::new(&cwd), &settings);
        crate::studio::team_config::team_config(&settings, &limits, layer.as_ref(), None)
    })
    .await
    .map_err(|e| e.to_string())
}

/// From the GUI (with load per session); without it, a local sample without sessions.
pub async fn memory_status(ctx: &McpCtx) -> Result<Value, String> {
    if let Some(Ok(Reply::Memory(st))) = ask_gui(ctx, Request::MemoryStatus).await
        && st.is_ready()
    {
        return Ok(memory_json(&st.sample));
    }
    let limits = crate::memory::Limits::load(&ctx.data_dir);
    let mut sampler = LocalSampler::new(ctx.fake_avail_mb);
    Ok(memory_json(&sampler.sample(&limits)))
}

fn capacity_result(granted: Result<(), String>) -> Value {
    match granted {
        Ok(()) => json!({ "granted": true }),
        Err(reason) => json!({ "granted": false, "reason": reason }),
    }
}

/// The GUI's answer; Err when it fails or does not serve the gate.
async fn gui_capacity(conn: &mut control::ControlConn, expect_mb: u64, timeout_s: u64) -> Result<Value, String> {
    let req = Request::WaitCapacity { expect_mb, timeout_s };
    let mut reply = control::request(conn, &req).await;
    loop {
        match reply {
            Ok(Reply::Granted { .. }) => return Ok(capacity_result(Ok(()))),
            Ok(Reply::Denied { reason }) => return Ok(capacity_result(Err(reason))),
            Ok(Reply::Waiting { .. }) => {}
            Ok(other) => return Err(unexpected(other)),
            Err(e) => return Err(e),
        }
        // `Waiting` arrives every 30 s.
        reply = control::next_reply_timeout(conn, Duration::from_secs(60)).await;
    }
}

/// Waits until `expect_mb` (+ margin) is available, at most `timeout_s` (clamped to 600).
/// Holds no slot. Without a working GUI gate the local sample decides, within the same
/// deadline.
pub async fn wait_for_capacity(expect_mb: u64, timeout_s: u64, ctx: &McpCtx) -> Result<Value, String> {
    let timeout_s = timeout_s.min(MAX_CAPACITY_WAIT_S);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_s);
    if let Some(mut conn) = control::connect(&ctx.control).await {
        match gui_capacity(&mut conn, expect_mb, timeout_s).await {
            Ok(v) => return Ok(v),
            Err(e) => eprintln!("adinverse-studio mcp: {e}; memakai gerbang lokal"),
        }
    }
    let mut sampler = LocalSampler::new(ctx.fake_avail_mb);
    let mut cache = LimitsCache::default();
    let need = Need::Capacity { expect_mb };
    let g = GateState::default();
    loop {
        let limits = cache.get(&ctx.data_dir);
        let s = sampler.sample(&limits);
        let reason = match decide(&need, &s, &g, &limits, s.at_ms) {
            Decision::Allow { .. } => return Ok(capacity_result(Ok(()))),
            Decision::Hold { reason } => reason_text(&reason),
        };
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Ok(capacity_result(Err(reason)));
        }
        tokio::time::sleep((deadline - now).min(Duration::from_secs(2))).await;
    }
}

const LEASE_NEEDS_GUI: &str = "Adinverse Studio belum berjalan; lease butuh aplikasi terbuka";

/// Sends a lease request to the GUI and reads `Waiting` frames until the final reply.
async fn lease_call(ctx: &McpCtx, req: Request) -> Result<Reply, String> {
    let mut conn = control::connect(&ctx.control).await.ok_or(LEASE_NEEDS_GUI)?;
    let mut reply = control::request(&mut conn, &req).await;
    loop {
        match reply {
            Ok(Reply::Waiting { .. }) => {}
            Ok(Reply::Error { message }) => return Err(message),
            other => return other,
        }
        reply = control::next_reply_timeout(&mut conn, Duration::from_secs(60)).await;
    }
}

fn lease_timeout(timeout_s: Option<u64>) -> u64 {
    timeout_s.unwrap_or(120).min(MAX_CAPACITY_WAIT_S)
}

fn expires_in_s(info: &LeaseInfo) -> u64 {
    info.expires_ms.saturating_sub(crate::memory::sampler::now_ms()) / 1000
}

/// Checks the id prefix with the shared rule before anything is sent.
fn require_kind(id: &str, want: IdKind, label: &str) -> Result<(), String> {
    if LeaseKind::of_id(id) == Some(want) { Ok(()) } else { Err(format!("bukan lease {label}: {id}")) }
}

#[derive(Debug, Deserialize)]
pub struct AcquireSlotInput {
    pub gate: String,
    pub expect_mb: Option<u64>,
    pub timeout_s: Option<u64>,
}

pub async fn acquire_slot(input: AcquireSlotInput, ctx: &McpCtx) -> Result<Value, String> {
    let gate = GateName::parse(&input.gate)?;
    if gate.is_assistant() {
        return Err("slot asisten diatur Adinverse Studio".into());
    }
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    let req = Request::SlotLease { gate, expect_mb: input.expect_mb, timeout_s: lease_timeout(input.timeout_s), holder };
    match lease_call(ctx, req).await? {
        Reply::Denied { reason } => Ok(json!({ "granted": false, "reason": reason })),
        Reply::Lease(info) => match &info.kind {
            LeaseKind::Slot { gate, slot } => Ok(json!({
                "granted": true,
                "lease_id": info.id,
                "gate": gate.as_str(),
                "slot": slot,
                "expires_in_s": expires_in_s(&info),
            })),
            _ => Err(unexpected(Reply::Lease(info))),
        },
        other => Err(unexpected(other)),
    }
}

pub async fn lease_account(pool: Option<String>, pools: Vec<String>, timeout_s: Option<u64>, ctx: &McpCtx) -> Result<Value, String> {
    let mut all: Vec<String> = pool.into_iter().chain(pools).collect();
    all.dedup();
    if all.is_empty() {
        return Err("isi pool atau pools".into());
    }
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    let req = Request::AccountLease { pools: all, timeout_s: lease_timeout(timeout_s), holder };
    match lease_call(ctx, req).await? {
        Reply::Denied { reason } => Ok(json!({ "granted": false, "reason": reason })),
        Reply::Lease(info) => match &info.kind {
            LeaseKind::Accounts { accounts } => Ok(json!({ "granted": true, "lease_id": info.id, "accounts": accounts })),
            _ => Err(unexpected(Reply::Lease(info))),
        },
        other => Err(unexpected(other)),
    }
}

async fn release(id: String, want: IdKind, label: &str, ctx: &McpCtx) -> Result<Value, String> {
    require_kind(&id, want, label)?;
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    match lease_call(ctx, Request::LeaseRelease { id, holder }).await? {
        Reply::Ok => Ok(json!({ "released": true })),
        other => Err(unexpected(other)),
    }
}

pub async fn release_slot(id: String, ctx: &McpCtx) -> Result<Value, String> {
    release(id, IdKind::Slot, "slot", ctx).await
}

pub async fn release_account(id: String, ctx: &McpCtx) -> Result<Value, String> {
    release(id, IdKind::Accounts, "akun", ctx).await
}

pub async fn renew_lease(id: String, ctx: &McpCtx) -> Result<Value, String> {
    if LeaseKind::of_id(&id).is_none() {
        return Err(format!("id lease tidak dikenal: {id}"));
    }
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    match lease_call(ctx, Request::LeaseRenew { id, holder }).await? {
        Reply::Lease(info) => Ok(json!({ "lease_id": info.id, "expires_in_s": expires_in_s(&info) })),
        other => Err(unexpected(other)),
    }
}

pub async fn release_by_holder(ctx: &McpCtx) -> Result<Value, String> {
    let holder = LeaseHolder::from_origin(&ctx.origin)?;
    match lease_call(ctx, Request::LeaseReleaseHolder { holder, include_assistant: false }).await? {
        Reply::Released { count } => Ok(json!({ "released": count })),
        other => Err(unexpected(other)),
    }
}

pub async fn list_leases(ctx: &McpCtx) -> Result<Value, String> {
    let me = LeaseHolder::from_origin(&ctx.origin)?;
    let (leases, usage) = match lease_call(ctx, Request::LeaseList).await? {
        Reply::Leases { leases, usage } => (leases, usage),
        other => return Err(unexpected(other)),
    };
    let now = crate::memory::sampler::now_ms();
    let leases: Vec<Value> = leases
        .iter()
        .map(|l| {
            let mut v = json!({
                "lease_id": l.id,
                "holder": l.holder.to_string(),
                "mine": l.holder == me,
                "age_s": now.saturating_sub(l.acquired_ms) / 1000,
                "expires_in_s": l.expires_ms.saturating_sub(now) / 1000,
            });
            match &l.kind {
                LeaseKind::Slot { gate, slot } => {
                    v["kind"] = json!("slot");
                    v["gate"] = json!(gate.as_str());
                    v["slot"] = json!(slot);
                }
                LeaseKind::Accounts { accounts } => {
                    v["kind"] = json!("accounts");
                    v["accounts"] = json!(accounts);
                }
            }
            v
        })
        .collect();
    let usage: Vec<Value> = usage.iter().map(|u| json!({ "gate": u.gate.as_str(), "in_use": u.in_use, "slots": u.slots })).collect();
    Ok(json!({ "leases": leases, "usage": usage }))
}

#[derive(Debug, Deserialize)]
pub struct QueueInput {
    pub title: String,
    pub prompt: String,
    pub session: Option<String>,
    pub cwd: Option<String>,
    pub branch: Option<String>,
    pub agent: Option<String>,
    pub persona: Option<String>,
}

fn task_json(t: &QueuedTask) -> Value {
    json!({
        "id": t.id,
        "title": t.spec.title,
        "state": t.state.label(),
        "message": match &t.state { TaskState::Failed { message } => Some(message.clone()), _ => None },
        "session": t.spec.session,
        "branch": t.spec.branch,
    })
}

/// Queues an agent task. Session and folder default to the calling agent's pane.
pub async fn queue_task(input: QueueInput, ctx: &McpCtx) -> Result<Value, String> {
    let session = input.session.or_else(|| ctx.origin.session.clone()).ok_or("session tidak diketahui; isi session")?;
    let cwd = input.cwd.or_else(|| ctx.cwd.clone()).ok_or("folder tidak diketahui; isi cwd")?;
    let spec = TaskSpec {
        title: input.title,
        prompt: input.prompt,
        session,
        cwd,
        branch: input.branch,
        agent: input.agent.unwrap_or_else(|| queue::model::DEFAULT_AGENT.into()),
        persona: input.persona,
        ..Default::default()
    };
    let (task, position) = match ask_queue(ctx, Request::QueueAdd(spec.clone())).await {
        Some(Ok(Reply::Queued { task, position })) => (task, position),
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => queue::add_in_file(&ctx.data_dir.join(queue::QUEUE_FILE), spec, Local::now())?,
    };
    Ok(json!({ "id": task.id, "position": position, "text": queue::added_line(&task, position) }))
}

pub async fn list_queue(ctx: &McpCtx) -> Result<Value, String> {
    let tasks = match ask_queue(ctx, Request::QueueList).await {
        Some(Ok(Reply::Tasks(t))) => t,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => queue::list_in_file(&ctx.data_dir.join(queue::QUEUE_FILE))?,
    };
    Ok(json!({ "tasks": tasks.iter().map(task_json).collect::<Vec<_>>() }))
}

pub async fn cancel_task(id: String, ctx: &McpCtx) -> Result<Value, String> {
    match ask_queue(ctx, Request::QueueCancel { id: id.clone() }).await {
        Some(Ok(Reply::Ok)) => {}
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => queue::cancel_in_file(&ctx.data_dir.join(queue::QUEUE_FILE), &id, Local::now())?,
    }
    Ok(json!({ "id": id, "cancelled": true }))
}

/// `path`, or the git root of the working folder, or the working folder itself.
pub fn target_path(ctx: &McpCtx, path: Option<String>) -> Result<PathBuf, String> {
    if let Some(p) = path {
        return Ok(PathBuf::from(p));
    }
    let cwd = ctx.cwd.as_deref().ok_or("path tidak diketahui")?;
    let root = std::process::Command::new("git")
        .args(["-C", cwd, "rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(PathBuf::from(root.unwrap_or_else(|| cwd.to_string())))
}

pub async fn mark_done(path: Option<String>, ctx: &McpCtx) -> Result<Value, String> {
    let target = target_path(ctx, path)?;
    let req = Request::FavoriteDone { path: target.to_string_lossy().into_owned() };
    match ask_gui(ctx, req).await {
        Some(Ok(Reply::Json(v))) => Ok(v),
        Some(Ok(Reply::Error { message })) => Err(message),
        Some(Ok(other)) => Err(unexpected(other)),
        Some(Err(e)) => Err(e),
        None => Err("Adinverse Studio belum berjalan; favorit tidak bisa ditandai selesai".into()),
    }
}

pub fn favorite_status(path: Option<String>, ctx: &McpCtx) -> Result<Value, String> {
    let target = target_path(ctx, path)?;
    let favs = crate::favorites::load_favs(&ctx.data_dir).map_err(|e| format!("state tidak terbaca: {e}"))?;
    let own = crate::favorites::same(&favs, &target);
    Ok(json!({
        "path": target.to_string_lossy(),
        "favorite": !own.is_empty(),
        "done": !own.is_empty() && own.iter().all(|f| f.done),
        "locked": !crate::favorites::locking(&favs, &target).is_empty(),
    }))
}

/// Tool descriptors for `tools/list`, sorted by name.
pub fn tool_list() -> Value {
    json!([
        {
            "name": "acquire_slot",
            "description": "Pinjam slot sebuah gate (mis. browser, heavy, gate project). Panggil acquire_slot sebelum membuka browser dan release_slot setelah menutupnya. Lease lepas sendiri setelah 15 menit tanpa pemakaian gate. Balas {granted:true, lease_id, gate, slot, expires_in_s} atau {granted:false, reason}. Gate assistant:* diatur Adinverse Studio.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "gate": { "type": "string", "description": "Nama gate, mis. browser" },
                    "expect_mb": { "type": "integer", "minimum": 0, "description": "Perkiraan memori yang dibutuhkan (MB, opsional)" },
                    "timeout_s": { "type": "integer", "minimum": 0, "maximum": 600, "description": "Batas tunggu dalam detik (maks 600, bawaan 120)" }
                },
                "required": ["gate"]
            }
        },
        {
            "name": "auto_progress",
            "description": "Orchestrator full auto: laporkan status satu butir lingkup (kerja, nunggu_qa, selesai, buntu). buntu wajib berisi pertanyaan di note dan masuk daftar keputusan user. Jawaban: {state, counts}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "item": { "type": "string", "description": "Id butir" },
                    "state": { "type": "string", "enum": ["kerja", "nunggu_qa", "selesai", "buntu"], "description": "Status baru" },
                    "note": { "type": "string", "description": "Catatan; wajib untuk buntu" },
                    "commit": { "type": "string", "description": "Commit hasil (opsional)" },
                    "pr": { "type": "string", "description": "Tautan PR (opsional)" },
                    "qa": { "type": "string", "description": "Hasil atau tautan QA (opsional)" }
                },
                "required": ["item", "state"]
            }
        },
        {
            "name": "auto_set_items",
            "description": "Orchestrator full auto: isi butir lingkup epic/query sekali saat mulai.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "description": "Butir lingkup, urut pengerjaan",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string", "description": "Id butir unik, mis. epic-1" },
                                "title": { "type": "string", "description": "Judul singkat" }
                            },
                            "required": ["id", "title"]
                        }
                    }
                },
                "required": ["items"]
            }
        },
        {
            "name": "cancel_reminder",
            "description": "Batalkan pengingat berdasarkan id.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string", "description": "Id pengingat, mis. r1abc" } },
                "required": ["id"]
            }
        },
        {
            "name": "cancel_task",
            "description": "Batalkan task antrian yang belum jalan. Task yang sedang jalan dihentikan di pane-nya.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string", "description": "Id task, mis. t1abc" } },
                "required": ["id"]
            }
        },
        {
            "name": "favorite_status",
            "description": "Status favorit sebuah path (default: root git folder kerja): favorit, selesai, terkunci. Terkunci = belum boleh ditutup atau dihapus.",
            "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } } }
        },
        {
            "name": "lease_account",
            "description": "Pinjam satu akun dari tiap pool (semua atau tidak sama sekali); satu akun hanya dipegang satu pemegang. Isi pool atau pools. Lepas dengan release_account setelah selesai. Lease lepas sendiri setelah 15 menit tanpa pemakaian gate. Balas {granted:true, lease_id, accounts:{pool:akun}} atau {granted:false, reason}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pool": { "type": "string", "description": "Satu nama pool, mis. admin" },
                    "pools": { "type": "array", "items": { "type": "string" }, "description": "Beberapa nama pool; digabung dengan pool" },
                    "timeout_s": { "type": "integer", "minimum": 0, "maximum": 600, "description": "Batas tunggu dalam detik (maks 600, bawaan 120)" }
                }
            }
        },
        {
            "name": "list_leases",
            "description": "Daftar lease slot dan akun yang sedang dipegang beserta pemakaian tiap gate. mine=true untuk milik pane pemanggil.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "list_queue",
            "description": "Daftar task antrian agent dengan statusnya (antre, meluncur, jalan, selesai, gagal, batal).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_reminders",
            "description": "Daftar pengingat yang masih aktif.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "mark_done",
            "description": "Tandai space favorit tempat kamu bekerja sebagai selesai, supaya boleh dibersihkan. Panggil hanya setelah kerja di space itu benar-benar selesai. path default: root git folder kerja.",
            "inputSchema": { "type": "object", "properties": { "path": { "type": "string" } } }
        },
        {
            "name": "memory_status",
            "description": "Status memori PC: level (OK/TIGHT/LOW/CRITICAL), RAM tersedia, swap kosong, beban per session (GB).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "notify",
            "description": "Kirim notifikasi desktop sekarang.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Judul notifikasi" },
                    "body": { "type": "string", "description": "Isi notifikasi (opsional)" }
                },
                "required": ["title"]
            }
        },
        {
            "name": "queue_task",
            "description": "Masukkan task ke antrian agent. Diluncurkan sebagai coding agent di space (atau worktree bila ada branch) baru saat memori cukup. Session dan folder bawaan dari pane pemanggil.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Judul task" },
                    "prompt": { "type": "string", "description": "Prompt untuk agent, dikirim apa adanya" },
                    "session": { "type": "string", "description": "Session herdr (bawaan: session pemanggil)" },
                    "cwd": { "type": "string", "description": "Folder kerja absolut (bawaan: folder pemanggil)" },
                    "branch": { "type": "string", "description": "Branch worktree baru (opsional)" },
                    "agent": { "type": "string", "description": "Jenis agent (bawaan: claude)" },
                    "persona": { "type": "string", "description": "Persona asisten Studio (mis. fe-assistant); menghitung ke batas asisten bidangnya." }
                },
                "required": ["title", "prompt"]
            }
        },
        {
            "name": "record_triage",
            "description": "Tim bugfix: catat hasil triage (ranah FE/BE/keduanya + bukti singkat) sebelum membagi tugas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "item": { "type": "string", "description": "Butir yang di-triage, mis. Form login" },
                    "domain": { "type": "string", "enum": ["fe", "be", "keduanya"], "description": "Ranah penyebab" },
                    "evidence": { "type": "string", "description": "Bukti singkat (maks 4000 karakter; yang panjang tulis ke file dan kirim path-nya)" }
                },
                "required": ["item", "domain", "evidence"]
            }
        },
        {
            "name": "release_account",
            "description": "Lepas lease akun (id berawalan a) dari lease_account.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lease_id": { "type": "string", "description": "Id lease akun, mis. a1" }
                },
                "required": ["lease_id"]
            }
        },
        {
            "name": "release_by_holder",
            "description": "Lepas semua lease slot dan akun milik pane pemanggil (slot asisten tidak ikut).",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "release_slot",
            "description": "Lepas lease slot (id berawalan s). Panggil setelah browser ditutup.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lease_id": { "type": "string", "description": "Id lease slot, mis. s1" }
                },
                "required": ["lease_id"]
            }
        },
        {
            "name": "remind",
            "description": "Jadwalkan pengingat. Waktu: HH:MM, 2026-11-27T09:00, atau relatif +30m / +2h / +1h30m.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": { "type": "string", "description": "Isi pengingat" },
                    "at": { "type": "string", "description": "Waktu: HH:MM, ISO lokal, atau +30m / +2h" },
                    "title": { "type": "string", "description": "Judul (opsional)" }
                },
                "required": ["message", "at"]
            }
        },
        {
            "name": "renew_lease",
            "description": "Perpanjang umur lease yang masih dipegang. Bila Adinverse Studio sempat restart, jawabannya lease tidak dikenal; pinjam ulang. Lease lepas sendiri setelah 15 menit tanpa pemakaian gate.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lease_id": { "type": "string", "description": "Id lease, mis. s1 atau a1" }
                },
                "required": ["lease_id"]
            }
        },
        {
            "name": "report_action",
            "description": "Laporkan hasil tindakan yang sudah di-approve (ok atau gagal) ke jejak tim.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "approval": { "type": "string", "description": "Id approval, mis. ap1" },
                    "ok": { "type": "boolean", "description": "Berhasil atau tidak" },
                    "note": { "type": "string", "description": "Catatan singkat (opsional)" }
                },
                "required": ["approval", "ok"]
            }
        },
        {
            "name": "report_task",
            "description": "Asisten: laporkan tugas selesai. Studio melepas slot heavy, slot browser, dan akun pinjamanmu (slot assistant:* tetap sampai senior memensiunkanmu), menandai tugas review, dan mengirim ringkasan + path ke senior. Tulis detail ke file laporan di folder hasil. Jawaban: {reported:true, released:<jumlah lease yang dilepas>}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "enum": ["selesai", "gagal", "butuh_keputusan"], "description": "Hasil tugas" },
                    "summary": { "type": "string", "description": "Ringkasan maks 15 baris dan 1500 karakter" },
                    "report_path": { "type": "string", "description": "Path file laporan yang sudah ada; relatif terhadap folder hasil tugas" }
                },
                "required": ["status", "summary", "report_path"]
            }
        },
        {
            "name": "request_approval",
            "description": "Minta izin tindakan keluar (target Makefile tim). Jawaban approved berisi perintah make persis yang boleh dijalankan sekali; pending = tunggu pesan Studio.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "Target Makefile tim, mis. push" },
                    "summary": { "type": "string", "description": "Ringkasan tindakan, 1 sampai 500 karakter" },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Argumen NAMA=nilai, mis. BRANCH=fe-1" }
                },
                "required": ["target", "summary"]
            }
        },
        {
            "name": "retire_assistant",
            "description": "Senior pemilik: pensiunkan asisten (terima hasilnya). Melepas semua slot dan akun yang masih dipegang pane itu, termasuk slot assistant:*, dan menutup space-nya; worktree dan branch tetap. Jawaban: {retired:true}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pane": { "type": "string", "description": "Id pane asisten, dari spawn_assistant" }
                },
                "required": ["pane"]
            }
        },
        {
            "name": "retire_senior",
            "description": "Orchestrator: pensiunkan senior yang konteksnya penuh. Tulis dulu ringkasan konteksnya ke file (relatif = folder hasil tim, mis. seniors/senior-be.md); senior tidak boleh punya asisten hidup. Menutup pane senior; spawn_senior berikutnya untuk persona itu menerima path ringkasannya. Jawaban: {retired:true}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "persona": { "type": "string", "description": "Id persona senior, mis. senior-be" },
                    "summary_path": { "type": "string", "description": "File ringkasan konteks (relatif ke folder hasil tim, atau absolut)" }
                },
                "required": ["persona", "summary_path"]
            }
        },
        {
            "name": "send_message",
            "description": "Kirim pesan ke anggota tim ini (id pane, atau id persona bila hanya satu). Studio membungkusnya dalam amplop `[studio from=<pane> persona=<id> task=<id tugas|->] <isi>`; pengirim selalu pane pemanggil. Isi maks 2000 karakter dan tidak boleh memuat `[studio `; teks panjang tulis ke file dan kirim path-nya. Pesan ditunda sampai penerima idle (tidak masuk di tengah giliran atau dialog izin): {delivered:true} bila langsung terkirim, {queued:true, position} bila menunggu.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": { "type": "string", "description": "Id pane anggota tim, atau id persona yang hanya punya satu anggota hidup, mis. senior-fe" },
                    "text": { "type": "string", "description": "Isi pesan (maks 2000 karakter)" },
                    "task": { "type": "string", "description": "Id tugas untuk amplop; bawaan id tugas pengirim" }
                },
                "required": ["to", "text"]
            }
        },
        {
            "name": "spawn_assistant",
            "description": "Senior: buat asisten untuk satu tugas, hanya untuk bidang senior pemanggil. Menunggu slot assistant:<bidang> (dan total); bila waktu habis atau batas project tercapai, jawabannya {spawned:false, reason}. Bila berhasil: {spawned:true, pane, task_id, results_dir}. Bila bidang diset subagent di Pengaturan, tidak ada pane yang dibuat: panggil tool Agent dengan subagent_type dan prompt dari hasilnya.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": { "type": "string", "description": "Tugas lengkap (maks 4000 karakter; tugas panjang tulis ke file dan kirim path-nya)" },
                    "field": { "type": "string", "description": "Bidang asisten; bawaan bidang senior pemanggil" },
                    "kind": { "type": "string", "description": "Hanya senior product: riset atau penulis" },
                    "title": { "type": "string", "description": "Judul pendek untuk sidebar; bawaan 60 karakter pertama tugas" },
                    "cwd": { "type": "string", "description": "Folder kerja asisten; bawaan folder senior" },
                    "branch": { "type": "string", "description": "Isi untuk memberi asisten worktree dan branch sendiri" },
                    "timeout_s": { "type": "integer", "description": "Maks tunggu slot dalam detik (bawaan 300, maks 600)", "minimum": 1, "maximum": 600 }
                },
                "required": ["task"]
            }
        },
        {
            "name": "spawn_senior",
            "description": "Orchestrator: tambahkan senior ke tim ini (mis. senior-designer).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "persona": { "type": "string", "description": "Id persona senior, mis. senior-designer" }
                },
                "required": ["persona"]
            }
        },
        {
            "name": "team_config",
            "description": "Konfigurasi tim untuk folder ini: persona aktif, batas asisten, slot gate, dan lapisan project (aturan, skill, perintah berat). Panggil saat mulai.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "wait_for_capacity",
            "description": "Tunggu sampai memori cukup sebelum menjalankan perintah berat. Tidak memegang slot. Balas {granted:true} atau {granted:false, reason} saat waktu habis.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "expect_mb": { "type": "integer", "minimum": 0, "description": "Perkiraan memori yang dibutuhkan (MB)" },
                    "timeout_s": { "type": "integer", "minimum": 0, "maximum": 600, "description": "Batas tunggu dalam detik (maks 600, bawaan 120)" }
                },
                "required": ["expect_mb"]
            }
        }
    ])
}

/// Runs a tool by name. Err = tool error (`isError: true`).
pub async fn call(name: &str, args: Value, ctx: &McpCtx) -> Result<Value, String> {
    fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, String> {
        serde_json::from_value(args).map_err(|e| format!("argumen tidak valid: {e}"))
    }
    #[derive(Deserialize)]
    struct PathArg {
        path: Option<String>,
    }
    #[derive(Deserialize)]
    struct IdArg {
        id: String,
    }
    #[derive(Deserialize)]
    struct LeaseIdArg {
        lease_id: String,
    }
    #[derive(Deserialize)]
    struct AccountArg {
        pool: Option<String>,
        #[serde(default)]
        pools: Vec<String>,
        timeout_s: Option<u64>,
    }
    #[derive(Deserialize)]
    struct CapacityArg {
        expect_mb: u64,
        #[serde(default = "default_timeout")]
        timeout_s: u64,
    }
    fn default_timeout() -> u64 {
        120
    }
    #[derive(Deserialize)]
    struct NotifyArg {
        title: String,
        body: Option<String>,
    }
    let args = if args.is_null() { json!({}) } else { args };
    match name {
        "remind" => remind(parse(args)?, ctx).await,
        "list_reminders" => list_reminders(ctx).await,
        "cancel_reminder" => cancel_reminder(parse::<IdArg>(args)?.id, ctx).await,
        "notify" => {
            let a = parse::<NotifyArg>(args)?;
            notify(a.title, a.body, ctx).await
        }
        "memory_status" => memory_status(ctx).await,
        "mark_done" => mark_done(parse::<PathArg>(args)?.path, ctx).await,
        "favorite_status" => favorite_status(parse::<PathArg>(args)?.path, ctx),
        "team_config" => team_config(ctx).await,
        "spawn_assistant" => {
            #[derive(Deserialize)]
            struct SpawnAssistantArg {
                task: String,
                field: Option<String>,
                kind: Option<String>,
                title: Option<String>,
                cwd: Option<String>,
                branch: Option<String>,
                timeout_s: Option<u64>,
            }
            let a = parse::<SpawnAssistantArg>(args)?;
            let op = crate::team::ops::TeamOp::SpawnAssistant {
                field: a.field,
                kind: a.kind,
                title: a.title,
                task: a.task,
                cwd: a.cwd,
                branch: a.branch,
                timeout_s: a.timeout_s.unwrap_or(300).clamp(1, 600),
            };
            super::team_tools::team_call(ctx, op).await
        }
        "report_task" => {
            #[derive(Deserialize)]
            struct ReportTaskArg {
                status: String,
                summary: String,
                report_path: String,
            }
            let a = parse::<ReportTaskArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::ReportTask { status: a.status, summary: a.summary, report_path: a.report_path }).await
        }
        "record_triage" => {
            #[derive(Deserialize)]
            struct TriageArg {
                item: String,
                domain: String,
                evidence: String,
            }
            let a = parse::<TriageArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::RecordTriage { item: a.item, domain: a.domain, evidence: a.evidence }).await
        }
        "request_approval" => {
            #[derive(Deserialize)]
            struct ApprovalArg {
                target: String,
                summary: String,
                #[serde(default)]
                args: Vec<String>,
            }
            let a = parse::<ApprovalArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::RequestApproval { target: a.target, summary: a.summary, args: a.args }).await
        }
        "report_action" => {
            #[derive(Deserialize)]
            struct ActionArg {
                approval: String,
                ok: bool,
                note: Option<String>,
            }
            let a = parse::<ActionArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::ReportAction { approval: a.approval, ok: a.ok, note: a.note }).await
        }
        "retire_assistant" => {
            #[derive(Deserialize)]
            struct RetireArg {
                pane: String,
            }
            let a = parse::<RetireArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::RetireAssistant { pane: a.pane }).await
        }
        "retire_senior" => {
            #[derive(Deserialize)]
            struct RetireSeniorArg {
                persona: String,
                summary_path: String,
            }
            let a = parse::<RetireSeniorArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::RetireSenior { persona: a.persona, summary_path: a.summary_path }).await
        }
        "auto_set_items" => {
            #[derive(Deserialize)]
            struct SetItemsArg {
                items: Vec<crate::team::ops::ItemReq>,
            }
            let a = parse::<SetItemsArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::AutoSetItems { items: a.items }).await
        }
        "auto_progress" => {
            #[derive(Deserialize)]
            struct ProgressArg {
                item: String,
                state: crate::team::auto::scope::ItemState,
                note: Option<String>,
                commit: Option<String>,
                pr: Option<String>,
                qa: Option<String>,
            }
            let a = parse::<ProgressArg>(args)?;
            super::team_tools::team_call(
                ctx,
                crate::team::ops::TeamOp::AutoProgress { item: a.item, state: a.state, note: a.note, commit: a.commit, pr: a.pr, qa: a.qa },
            )
            .await
        }
        "send_message" => {
            #[derive(Deserialize)]
            struct SendMessageArg {
                to: String,
                text: String,
                task: Option<String>,
            }
            let a = parse::<SendMessageArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::SendMessage { to: a.to, text: a.text, task: a.task }).await
        }
        "spawn_senior" => {
            #[derive(Deserialize)]
            struct PersonaArg {
                persona: String,
            }
            let a = parse::<PersonaArg>(args)?;
            super::team_tools::team_call(ctx, crate::team::ops::TeamOp::SpawnSenior { persona: a.persona }).await
        }
        "queue_task" => queue_task(parse(args)?, ctx).await,
        "list_queue" => list_queue(ctx).await,
        "cancel_task" => cancel_task(parse::<IdArg>(args)?.id, ctx).await,
        "wait_for_capacity" => {
            let a = parse::<CapacityArg>(args)?;
            wait_for_capacity(a.expect_mb, a.timeout_s, ctx).await
        }
        "acquire_slot" => acquire_slot(parse(args)?, ctx).await,
        "release_slot" => release_slot(parse::<LeaseIdArg>(args)?.lease_id, ctx).await,
        "renew_lease" => renew_lease(parse::<LeaseIdArg>(args)?.lease_id, ctx).await,
        "list_leases" => list_leases(ctx).await,
        "release_by_holder" => release_by_holder(ctx).await,
        "lease_account" => {
            let a = parse::<AccountArg>(args)?;
            lease_account(a.pool, a.pools, a.timeout_s, ctx).await
        }
        "release_account" => release_account(parse::<LeaseIdArg>(args)?.lease_id, ctx).await,
        other => Err(format!("tool tidak dikenal: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datafile::read_json;
    use crate::reminders::store::ReminderFile;

    fn ctx(dir: &std::path::Path) -> McpCtx {
        McpCtx {
            data_dir: dir.to_path_buf(),
            control: "nope".into(),
            origin: Origin { pane_id: Some("p1".into()), ..Default::default() },
            fake_avail_mb: None,
            cwd: Some(dir.to_string_lossy().into_owned()),
        }
    }

    #[tokio::test]
    async fn queue_tools_without_gui_use_the_file_and_pane_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = ctx(dir.path());
        assert_eq!(
            call("queue_task", json!({"title": "t", "prompt": "p"}), &c).await.unwrap_err(),
            "session tidak diketahui; isi session"
        );
        c.origin.session = Some("hs-p2c".into());
        let v = call("queue_task", json!({"title": "judul tugas", "prompt": "balas OK"}), &c).await.unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        assert_eq!(v["position"], 1);
        assert_eq!(v["text"], format!("Task {id} masuk antrian (posisi 1)"));
        let f: queue::QueueFile = read_json(&dir.path().join(queue::QUEUE_FILE)).unwrap();
        assert_eq!(f.tasks[0].spec.session, "hs-p2c");
        assert_eq!(f.tasks[0].spec.cwd, dir.path().to_string_lossy());
        assert_eq!(f.tasks[0].spec.agent, "claude");
        let l = call("list_queue", json!({}), &c).await.unwrap();
        assert_eq!(l["tasks"][0]["state"], "antre");
        assert_eq!(l["tasks"][0]["title"], "judul tugas");
        assert_eq!(call("cancel_task", json!({"id": id}), &c).await.unwrap()["cancelled"], true);
        assert!(call("cancel_task", json!({"id": id}), &c).await.is_err());
        let names: Vec<String> = tool_list().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        assert!(names.contains(&"queue_task".to_string()));
    }

    #[tokio::test]
    async fn remind_tool_without_gui_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        let v = remind(RemindInput { message: "cek".into(), at: "+30m".into(), title: None }, &ctx)
            .await
            .unwrap();
        assert!(v["id"].as_str().unwrap().starts_with('r'));
        assert!(v["at"].as_str().unwrap().contains('T'));
        assert!(!v["atText"].as_str().unwrap().is_empty());
        let f: ReminderFile = read_json(&ctx.data_dir.join(REMINDERS_FILE)).unwrap();
        assert_eq!(f.reminders[0].origin.pane_id.as_deref(), Some("p1"));
    }

    #[tokio::test]
    async fn bad_time_is_tool_error() {
        let dir = tempfile::tempdir().unwrap();
        let r = remind(RemindInput { message: "x".into(), at: "nanti".into(), title: None }, &ctx(dir.path())).await;
        assert!(r.is_err());
        assert!(
            remind(RemindInput { message: " ".into(), at: "+1m".into(), title: None }, &ctx(dir.path()))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn list_and_cancel_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let v = call("remind", json!({"message": "m", "at": "+1h", "title": "t"}), &c).await.unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let l = call("list_reminders", Value::Null, &c).await.unwrap();
        assert_eq!(l["reminders"].as_array().unwrap().len(), 1);
        assert_eq!(l["reminders"][0]["title"], "t");
        let r = call("cancel_reminder", json!({"id": id}), &c).await.unwrap();
        assert_eq!(r["cancelled"], true);
        assert_eq!(call("cancel_reminder", json!({"id": id}), &c).await.unwrap_err(), reminders::not_found_message(&id));
        assert!(call("list_reminders", json!({}), &c).await.unwrap()["reminders"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn bad_arguments_and_unknown_tool() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        assert!(call("remind", json!({"message": "x"}), &c).await.unwrap_err().starts_with("argumen tidak valid"));
        assert!(call("nope", json!({}), &c).await.is_err());
        assert!(notify("  ".into(), None, &c).await.is_err());
    }

    #[test]
    fn notify_throttle_per_title_and_per_minute() {
        let mut t = NotifyThrottle::new();
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        t.allow("selesai", at(0)).unwrap();
        assert!(t.allow("selesai", at(4)).is_err(), "same title within 5 s");
        t.allow("lain", at(4)).unwrap();
        t.allow("selesai", at(5)).unwrap();
        for i in 0..9 {
            t.allow(&format!("n{i}"), at(10)).unwrap();
        }
        let e = t.allow("satu lagi", at(10)).unwrap_err();
        assert!(e.contains("maks 12 per menit"), "{e}");
        // A minute after the first ones, room again.
        t.allow("satu lagi", at(60)).unwrap();
    }

    #[test]
    fn tool_names_sorted() {
        let names: Vec<_> = tool_list().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(
            names,
            ["acquire_slot", "auto_progress", "auto_set_items", "cancel_reminder", "cancel_task", "favorite_status", "lease_account", "list_leases", "list_queue", "list_reminders", "mark_done", "memory_status", "notify", "queue_task", "record_triage", "release_account", "release_by_holder", "release_slot", "remind", "renew_lease", "report_action", "report_task", "request_approval", "retire_assistant", "retire_senior", "send_message", "spawn_assistant", "spawn_senior", "team_config", "wait_for_capacity"]
        );
    }

    #[tokio::test]
    async fn favorite_tools_read_state_and_need_the_app_to_mark() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(crate::app::persist::STATE_FILE),
            r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w","label":"K","path":"/nonexistent-fav/r/wt"}]}"#,
        )
        .unwrap();
        let c = ctx(dir.path());
        let v = call("favorite_status", json!({"path": "/nonexistent-fav/r/wt"}), &c).await.unwrap();
        assert_eq!(v, json!({"path": "/nonexistent-fav/r/wt", "favorite": true, "done": false, "locked": true}));
        let v = call("favorite_status", json!({"path": "/nonexistent-fav/other"}), &c).await.unwrap();
        assert_eq!(v["favorite"], false);
        assert_eq!(v["locked"], false);
        let v = call("favorite_status", json!({"path": "/nonexistent-fav/r/wt/.worktrees/x"}), &c).await.unwrap();
        assert_eq!(v["favorite"], false, "a favorite parent folder does not make a worktree a favorite");
        assert_eq!(v["locked"], false);
        let before = std::fs::read(dir.path().join(crate::app::persist::STATE_FILE)).unwrap();
        assert_eq!(
            call("mark_done", json!({"path": "/nonexistent-fav/r/wt"}), &c).await.unwrap_err(),
            "Adinverse Studio belum berjalan; favorit tidak bisa ditandai selesai"
        );
        assert_eq!(std::fs::read(dir.path().join(crate::app::persist::STATE_FILE)).unwrap(), before, "no file write");
    }

    #[test]
    fn target_path_defaults_to_git_root_of_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::process::Command::new("git").args(["init", "-q"]).current_dir(&root).status().unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let c = McpCtx { cwd: Some(root.join("sub").to_string_lossy().into_owned()), ..ctx(&root) };
        assert_eq!(target_path(&c, None).unwrap(), root);
        assert_eq!(target_path(&c, Some("/x".into())).unwrap(), std::path::PathBuf::from("/x"));
        let none = McpCtx { cwd: None, ..ctx(&root) };
        assert_eq!(target_path(&none, None).unwrap_err(), "path tidak diketahui");
    }

    fn local(dir: &std::path::Path, avail: u64) -> McpCtx {
        McpCtx { fake_avail_mb: Some(avail), ..ctx(dir) }
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_capacity_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let c = local(dir.path(), 5000);
        let t0 = tokio::time::Instant::now();
        let v = call("wait_for_capacity", json!({"expect_mb": 2000, "timeout_s": 1}), &c).await.unwrap();
        assert_eq!(v, json!({"granted": false, "reason": "tersedia 4,9 GB, butuh 6,0 GB"}));
        assert_eq!((tokio::time::Instant::now() - t0).as_secs(), 1);
        // Clamped to 600 s.
        let t0 = tokio::time::Instant::now();
        let v = wait_for_capacity(2000, 9999, &c).await.unwrap();
        assert_eq!(v["granted"], false);
        assert_eq!((tokio::time::Instant::now() - t0).as_secs(), 600);
        let v = wait_for_capacity(2000, 1, &local(dir.path(), 9000)).await.unwrap();
        assert_eq!(v, json!({"granted": true}));
    }

    #[tokio::test]
    async fn wait_for_capacity_through_gui() {
        let dir = tempfile::tempdir().unwrap();
        let name = control::control_name(dir.path(), &dir.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let (tx, rx) = tokio::sync::watch::channel(Sample { at_ms: 1, avail_mb: 5000, ..Default::default() });
        let gate = crate::gate::GateService::with_limits(
            rx,
            std::sync::Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.path().to_path_buf(),
            crate::memory::Limits::default(),
        );
        let _srv = control::spawn_server(
            name.clone(),
            std::sync::Arc::new(control::handler::AppControl {
                reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()),
                memory: Some(crate::memory::MemoryWatch { rx: tx.subscribe(), history: Default::default() }),
                gate: Some(gate),
                queue: None,
                studio: None,
                caller_lookup: None,
                teams: None,
                favorites: None,
            }),
        );
        // The local fake says plenty: the answer must come from the GUI.
        let c = McpCtx { control: name, ..local(dir.path(), 20000) };
        let v = wait_for_capacity(2000, 1, &c).await.unwrap();
        assert_eq!(v, json!({"granted": false, "reason": "tersedia 4,9 GB, butuh 6,0 GB"}));
        let m = memory_status(&c).await.unwrap();
        assert_eq!(m["availGb"], 4.9);
        assert_eq!(m["level"], "OK", "level comes from the GUI sample");
        assert_eq!(m["sessions"], json!([]));
    }

    struct Broken;
    impl control::ControlHandler for Broken {
        fn handle(&self, _req: Request, out: control::ReplySink) -> control::BoxFuture<'_, ()> {
            Box::pin(async move {
                out.send(Reply::Error { message: "rusak".into() }).await;
            })
        }
    }

    #[tokio::test]
    async fn wait_for_capacity_falls_back_to_local_on_gui_error() {
        let dir = tempfile::tempdir().unwrap();
        let name = control::control_name(dir.path(), &dir.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let _srv = control::spawn_server(name.clone(), std::sync::Arc::new(Broken));
        let c = McpCtx { control: name.clone(), ..local(dir.path(), 9000) };
        assert_eq!(wait_for_capacity(2000, 1, &c).await.unwrap(), json!({"granted": true}));
        let c = McpCtx { control: name, ..local(dir.path(), 5000) };
        assert_eq!(wait_for_capacity(2000, 1, &c).await.unwrap()["granted"], false);
    }

    #[tokio::test]
    async fn memory_status_without_gui_is_local() {
        let dir = tempfile::tempdir().unwrap();
        let v = call("memory_status", json!({}), &local(dir.path(), 5222)).await.unwrap();
        assert_eq!(v, json!({"level": "LOW", "availGb": 5.1, "swapFreeGb": 0.0, "sessions": []}));
    }

    #[tokio::test]
    async fn team_config_without_gui_is_local() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join("STUDIO.md"), "---\nversion: 1\n---\n## Definisi selesai\nOk.\n").unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let mut s = crate::studio::settings::TeamSettings::default_for(None);
        s.enabled = true;
        crate::studio::settings::save(&data, &s).unwrap();
        let c = McpCtx { cwd: Some(repo.to_string_lossy().into_owned()), ..ctx(&data) };
        let v = call("team_config", json!({}), &c).await.unwrap();
        assert_eq!(v["enabled"], true);
        assert_eq!(v["project"]["studio_md"], repo.join("STUDIO.md").to_string_lossy().as_ref());
        assert!(v["team"].is_null());
    }

    fn lease_ctx(dir: &std::path::Path, control: String) -> McpCtx {
        let mut c = McpCtx { control, ..ctx(dir) };
        c.origin.session = Some("hs-a".into());
        c
    }

    fn gui_server(dir: &std::path::Path) -> (String, tokio::task::JoinHandle<()>) {
        let name = control::control_name(dir, &dir.file_name().unwrap().to_string_lossy().replace('.', ""));
        let (tx, rx) = tokio::sync::watch::channel(Sample { at_ms: 1, avail_mb: 20000, ..Default::default() });
        let gate = crate::gate::GateService::with_limits(
            rx,
            std::sync::Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.to_path_buf(),
            crate::memory::Limits::default(),
        );
        let srv = control::spawn_server(
            name.clone(),
            std::sync::Arc::new(control::handler::AppControl {
                reminders: crate::reminders::scheduler::ReminderService::headless(dir),
                memory: Some(crate::memory::MemoryWatch { rx: tx.subscribe(), history: Default::default() }),
                gate: Some(gate),
                queue: None,
                studio: None,
                caller_lookup: None,
                teams: None,
                favorites: None,
            }),
        );
        std::mem::forget(tx);
        (name, srv)
    }

    #[tokio::test]
    async fn lease_tools_need_gui() {
        let dir = tempfile::tempdir().unwrap();
        let c = lease_ctx(dir.path(), "nope".into());
        let e = call("acquire_slot", json!({"gate": "browser"}), &c).await.unwrap_err();
        assert!(e.contains("belum berjalan"), "{e}");
        assert!(call("list_leases", json!({}), &c).await.unwrap_err().contains("belum berjalan"));
    }

    #[tokio::test]
    async fn lease_tools_need_pane() {
        let dir = tempfile::tempdir().unwrap();
        let (name, _srv) = gui_server(dir.path());
        let c = McpCtx { origin: Origin::default(), ..lease_ctx(dir.path(), name) };
        let e = call("acquire_slot", json!({"gate": "browser"}), &c).await.unwrap_err();
        assert!(e.contains("pane herdr"), "{e}");
    }

    #[tokio::test]
    async fn acquire_list_release_through_gui() {
        let dir = tempfile::tempdir().unwrap();
        let (name, _srv) = gui_server(dir.path());
        let c = lease_ctx(dir.path(), name);
        let v = call("acquire_slot", json!({"gate": "browser"}), &c).await.unwrap();
        assert_eq!(v["granted"], true);
        assert_eq!(v["lease_id"], "s1");
        assert_eq!(v["gate"], "browser");
        assert_eq!(v["slot"], 1);
        assert!(v["expires_in_s"].as_u64().unwrap() > 800);
        let l = call("list_leases", json!({}), &c).await.unwrap();
        assert_eq!(l["leases"].as_array().unwrap().len(), 1);
        assert_eq!(l["leases"][0]["mine"], true);
        assert_eq!(l["leases"][0]["kind"], "slot");
        assert_eq!(l["leases"][0]["holder"], "hs-a/p1");
        let u = l["usage"].as_array().unwrap().iter().find(|u| u["gate"] == "browser").unwrap();
        assert_eq!(u["in_use"], 1);
        let e = call("release_slot", json!({"lease_id": "a1"}), &c).await.unwrap_err();
        assert!(e.contains("bukan lease slot"), "{e}");
        let r = call("renew_lease", json!({"lease_id": "s1"}), &c).await.unwrap();
        assert_eq!(r["lease_id"], "s1");
        assert_eq!(call("release_slot", json!({"lease_id": "s1"}), &c).await.unwrap()["released"], true);
        let v = call("acquire_slot", json!({"gate": "browser"}), &c).await.unwrap();
        assert_eq!(v["granted"], true);
        assert_eq!(call("release_by_holder", json!({}), &c).await.unwrap()["released"], 1);
    }

    #[tokio::test]
    async fn assistant_gate_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (name, _srv) = gui_server(dir.path());
        let c = lease_ctx(dir.path(), name);
        let e = call("acquire_slot", json!({"gate": "assistant:fe"}), &c).await.unwrap_err();
        assert!(e.contains("slot asisten diatur Adinverse Studio"), "{e}");
    }

    #[tokio::test]
    async fn lease_account_merges_pool_args() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(crate::gate::accounts::POOLS_FILE), r#"{"pools":{"admin":["ADMIN1"],"bo":["BO1"]}}"#).unwrap();
        let (name, _srv) = gui_server(dir.path());
        let c = lease_ctx(dir.path(), name);
        assert_eq!(call("lease_account", json!({}), &c).await.unwrap_err(), "isi pool atau pools");
        let v = call("lease_account", json!({"pool": "admin", "pools": ["bo"]}), &c).await.unwrap();
        assert_eq!(v["granted"], true);
        assert_eq!(v["lease_id"], "a1");
        assert_eq!(v["accounts"], json!({"admin": "ADMIN1", "bo": "BO1"}));
        let e = call("release_account", json!({"lease_id": "s1"}), &c).await.unwrap_err();
        assert!(e.contains("bukan lease akun"), "{e}");
        assert_eq!(call("release_account", json!({"lease_id": "a1"}), &c).await.unwrap()["released"], true);
    }
}
