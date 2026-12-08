pub mod args;
pub mod heavy;
pub mod hook;
pub mod hook_external;
pub mod hook_rules;
pub mod lease;

pub use args::{Cmd, FavoriteCmd, HeavyArgs, HookCmd, LeaseCmd, QueueCmd, RemindArgs, TableConvertArgs, parse_cli, parse_cli_or_exit};

use crate::control::{self, Reply, Request};
use crate::queue;
use crate::reminders::{self, REMINDERS_FILE, store, when};
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Menjalankan subperintah dan mengembalikan exit code. Runtime tokio dibuat sendiri
/// (current_thread) supaya proses CLI ringan.
pub fn run(cmd: Cmd) -> i32 {
    if let Cmd::TableConvert(args) = cmd {
        return run_table_convert(&args);
    }
    if let Cmd::Hook(HookCmd::PreToolUse) = cmd {
        return run_hook_pre_tool_use();
    }
    match crate::migrate::prepare_default() {
        Some(Ok(crate::migrate::Startup::LegacyRunning)) => {
            eprintln!("Herdr Shell lama masih berjalan. Keluar lewat menu tray Herdr Shell (Keluar), lalu ulangi perintah ini.");
            return 1;
        }
        Some(Err(e)) => {
            eprintln!("migrasi data gagal: {e}");
            return 1;
        }
        _ => {}
    }
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("gagal membuat runtime: {e}");
            return 1;
        }
    };
    rt.block_on(dispatch(cmd))
}

/// Hook stdin is read best-effort. Exit 0 always (allow or a deny JSON on stdout); no migrate
/// and no runtime here: the hook runs on every Bash call and must stay fast. Fail-open only for panes that are not Studio panes.
fn run_hook_pre_tool_use() -> i32 {
    use std::io::{Read, Write};
    let mut input = String::new();
    let _ = std::io::stdin().lock().read_to_string(&mut input);
    let env: HashMap<String, String> = std::env::vars().collect();
    hook::install_panic_guard(&env);
    let Some(data_dir) = control::cli_data_dir() else {
        let out = hook::unavailable(&env);
        let _ = std::io::stdout().write_all(out.as_bytes());
        return 0;
    };
    let control = control::control_name(&data_dir, &control::current_user());
    let (out, code) = hook::run_pre_tool_use(&input, &env, &data_dir, &control);
    if !out.is_empty() {
        let _ = std::io::stdout().write_all(out.as_bytes());
    }
    code
}

/// Sandboxed spreadsheet conversion (no runtime, no app data dir). Exit 0 = done,
/// `EXIT_HANDLED` = message on stderr; anything else (abort on the memory limit, signal)
/// is reported by the parent as a generic failure.
fn run_table_convert(args: &TableConvertArgs) -> i32 {
    use crate::fs::table::{convert, sandbox};
    if let Some(mem) = args.max_mem
        && let Err(e) = sandbox::limit_self(mem)
    {
        eprintln!("batas memori gagal dipasang: {e}");
        return sandbox::EXIT_HANDLED;
    }
    match convert::run(&args.input, args.sheet, &args.out) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            sandbox::EXIT_HANDLED
        }
    }
}

/// Exit code and text of `favorite status`: 0 = may be cleaned up, 3 = locked by a
/// favorite that is not done (one line each), 1 = `state.json` unreadable.
pub fn favorite_status(data_dir: &Path, target: &Path) -> (i32, String) {
    let favs = match crate::favorites::load_favs(data_dir) {
        Ok(f) => f,
        Err(e) => return (1, format!("state tidak terbaca: {e}")),
    };
    let locked = crate::favorites::locking(&favs, target);
    if locked.is_empty() {
        return (0, format!("boleh: {}", target.display()));
    }
    let lines: Vec<String> = locked
        .iter()
        .map(|f| format!("terkunci: {} ({}) {}", f.label, f.session, f.path.as_deref().unwrap_or("")))
        .collect();
    (3, lines.join("\n"))
}

/// Lingkungan satu pemanggilan CLI: folder data app, nama kanal kontrol GUI, env, waktu.
pub struct CliCtx {
    pub data_dir: PathBuf,
    pub control: String,
    pub env: HashMap<String, String>,
    pub now: DateTime<Local>,
}

impl CliCtx {
    pub fn from_process() -> Result<Self, String> {
        let data_dir = control::cli_data_dir().ok_or("folder data aplikasi tidak ditemukan")?;
        // Best effort: a failure shows up on the first file write.
        let _ = control::ensure_private_dir(&data_dir);
        let control = control::control_name(&data_dir, &control::current_user());
        Ok(Self { data_dir, control, env: std::env::vars().collect(), now: Local::now() })
    }

    fn reminders_path(&self) -> PathBuf {
        self.data_dir.join(REMINDERS_FILE)
    }
}

async fn dispatch(cmd: Cmd) -> i32 {
    if matches!(cmd, Cmd::Mcp) {
        return match crate::mcp::McpCtx::from_process() {
            Ok(ctx) => match crate::mcp::serve_stdio(ctx).await {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            },
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    let ctx = match CliCtx::from_process() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let result = match cmd {
        Cmd::Heavy(args) => return heavy::run_heavy(args, &ctx.data_dir, &ctx.control).await,
        Cmd::Lease(cmd) => return lease::run_lease(cmd, &ctx.control, &ctx.env).await,
        Cmd::Remind(args) => run_remind(&args, &ctx).await,
        Cmd::Reminders => run_reminders(&ctx).await,
        Cmd::Queue(q) => run_queue(q, &ctx).await,
        Cmd::Favorite(FavoriteCmd::Status { path }) => {
            let (code, text) = favorite_status(&ctx.data_dir, &path);
            if code == 1 {
                eprintln!("{text}");
            } else {
                println!("{text}");
            }
            return code;
        }
        Cmd::Mcp | Cmd::TableConvert(_) | Cmd::Hook(_) => unreachable!("handled above"),
    };
    match result {
        Ok(out) => {
            println!("{out}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// One request to the GUI; `None` when the GUI is not running.
async fn ask_gui(ctx: &CliCtx, req: Request) -> Option<Result<Reply, String>> {
    let mut conn = control::connect(&ctx.control).await?;
    Some(control::request(&mut conn, &req).await)
}

/// Like `ask_gui`, but a GUI without a running queue counts as no GUI: the file is used.
async fn ask_queue(ctx: &CliCtx, req: Request) -> Option<Result<Reply, String>> {
    match ask_gui(ctx, req).await {
        Some(Ok(Reply::Error { message })) if message == queue::NOT_RUNNING_MESSAGE => None,
        other => other,
    }
}

fn unexpected(reply: Reply) -> String {
    match reply {
        Reply::Error { message } | Reply::Denied { reason: message } => message,
        other => format!("balasan tidak terduga: {other:?}"),
    }
}

fn io_err(e: std::io::Error) -> String {
    format!("gagal membaca/menulis {REMINDERS_FILE}: {e}")
}

/// `remind --at <waktu> <pesan>` atau `remind --cancel <id>`. Ok = stdout, Err = stderr (exit 1).
pub async fn run_remind(args: &RemindArgs, ctx: &CliCtx) -> Result<String, String> {
    if let Some(id) = &args.cancel {
        let found = match ask_gui(ctx, Request::CancelReminder { id: id.clone() }).await {
            Some(Ok(Reply::Ok)) => true,
            Some(Ok(Reply::Error { message })) if message == reminders::not_found_message(id) => false,
            Some(Ok(other)) => return Err(unexpected(other)),
            Some(Err(e)) => return Err(e),
            None => reminders::cancel_in_file(&ctx.reminders_path(), id).map_err(io_err)?,
        };
        return if found {
            Ok(format!("Pengingat {id} dihapus"))
        } else {
            Err(reminders::not_found_message(id))
        };
    }
    let (Some(at), Some(message)) = (&args.at, &args.message) else {
        return Err("Pakai: adinverse-studio remind --at <waktu> <pesan>  atau  remind --cancel <id>".into());
    };
    let at = when::parse_when(at, ctx.now)?;
    let origin = store::origin_from_env(&ctx.env);
    let req = Request::Remind {
        at,
        message: message.clone(),
        title: args.title.clone(),
        origin: origin.clone(),
    };
    let r = match ask_gui(ctx, req).await {
        Some(Ok(Reply::Reminder(r))) => r,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => reminders::schedule_in_file(
            &ctx.reminders_path(),
            at,
            message.clone(),
            args.title.clone(),
            origin,
            ctx.now,
        )
        .map_err(io_err)?,
    };
    Ok(format!(
        "Pengingat dijadwalkan {}: {} (id {})",
        when::format_id(&r.at),
        r.message,
        r.id
    ))
}

fn queue_path(ctx: &CliCtx) -> PathBuf {
    ctx.data_dir.join(queue::QUEUE_FILE)
}

/// `queue add|list|cancel`. Lewat GUI bila jalan; tanpa GUI menulis `queue.json`, yang
/// dijalankan saat GUI start.
pub async fn run_queue(cmd: QueueCmd, ctx: &CliCtx) -> Result<String, String> {
    match cmd {
        QueueCmd::Add { title, prompt, session, cwd, branch, agent, persona } => {
            let spec = queue::TaskSpec { title, prompt, session, cwd, branch, agent, persona, ..Default::default() };
            let (task, position) = match ask_queue(ctx, Request::QueueAdd(spec.clone())).await {
                Some(Ok(Reply::Queued { task, position })) => (task, position),
                Some(Ok(other)) => return Err(unexpected(other)),
                Some(Err(e)) => return Err(e),
                None => queue::add_in_file(&queue_path(ctx), spec, ctx.now)?,
            };
            Ok(queue::added_line(&task, position))
        }
        QueueCmd::List => {
            let tasks = match ask_queue(ctx, Request::QueueList).await {
                Some(Ok(Reply::Tasks(t))) => t,
                Some(Ok(other)) => return Err(unexpected(other)),
                Some(Err(e)) => return Err(e),
                None => queue::list_in_file(&queue_path(ctx))?,
            };
            Ok(queue::list_lines(&tasks))
        }
        QueueCmd::Cancel { id } => {
            match ask_queue(ctx, Request::QueueCancel { id: id.clone() }).await {
                Some(Ok(Reply::Ok)) => {}
                Some(Ok(other)) => return Err(unexpected(other)),
                Some(Err(e)) => return Err(e),
                None => queue::cancel_in_file(&queue_path(ctx), &id, ctx.now)?,
            }
            Ok(format!("Task {id} dibatalkan"))
        }
    }
}

/// `reminders`: satu baris per pengingat aktif.
pub async fn run_reminders(ctx: &CliCtx) -> Result<String, String> {
    let list = match ask_gui(ctx, Request::ListReminders).await {
        Some(Ok(Reply::Reminders(v))) => v,
        Some(Ok(other)) => return Err(unexpected(other)),
        Some(Err(e)) => return Err(e),
        None => reminders::active_in_file(&ctx.reminders_path()).map_err(io_err)?,
    };
    if list.is_empty() {
        return Ok("Tidak ada pengingat aktif".into());
    }
    Ok(list
        .iter()
        .map(|r| format!("{}  {}  {}", r.id, when::format_id(&r.at), r.message))
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorite_status_codes() {
        let dir = tempfile::tempdir().unwrap();
        let target = std::path::Path::new("/nonexistent-fav/r/wt");
        assert_eq!(favorite_status(dir.path(), target).0, 0);
        let state = dir.path().join(crate::app::persist::STATE_FILE);
        std::fs::write(&state, r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w","label":"Kerja","path":"/nonexistent-fav/r/wt"}]}"#).unwrap();
        let (code, text) = favorite_status(dir.path(), target);
        assert_eq!(code, 3);
        assert!(text.contains("Kerja") && text.contains("(s)"), "{text}");
        std::fs::write(&state, r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w","label":"Kerja","path":"/nonexistent-fav/r/wt","done":true}]}"#).unwrap();
        let (code, text) = favorite_status(dir.path(), target);
        assert_eq!(code, 0);
        assert!(text.starts_with("boleh: "), "{text}");
        std::fs::write(&state, "{").unwrap();
        assert_eq!(favorite_status(dir.path(), target).0, 1);
    }
    use crate::control::{handler::AppControl, spawn_server};
    use crate::datafile::read_json;
    use std::sync::Arc;

    fn ctx(dir: &std::path::Path) -> CliCtx {
        CliCtx {
            data_dir: dir.to_path_buf(),
            // unique per test: Windows pipe names are global
            control: control::control_name(dir, &dir.file_name().unwrap().to_string_lossy().replace('.', "")),
            env: [("HERDR_PANE_ID".to_string(), "p1".to_string())].into_iter().collect(),
            now: Local::now(),
        }
    }

    fn remind_args(at: Option<&str>, msg: Option<&str>, cancel: Option<&str>) -> RemindArgs {
        RemindArgs {
            at: at.map(Into::into),
            title: None,
            cancel: cancel.map(Into::into),
            message: msg.map(Into::into),
        }
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    #[test]
    fn cli_remind_without_gui_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let out = block(run_remind(&remind_args(Some("+30m"), Some("cek build"), None), &c)).unwrap();
        assert!(out.starts_with("Pengingat dijadwalkan "), "{out}");
        let f: store::ReminderFile = read_json(&dir.path().join(REMINDERS_FILE)).unwrap();
        assert_eq!(f.reminders.len(), 1);
        assert_eq!(f.reminders[0].origin.pane_id.as_deref(), Some("p1"));
        assert!(out.ends_with(&format!(": cek build (id {})", f.reminders[0].id)), "{out}");

        let list = block(run_reminders(&c)).unwrap();
        assert!(list.starts_with(&format!("{}  ", f.reminders[0].id)), "{list}");
        let id = f.reminders[0].id.clone();
        let gone = block(run_remind(&remind_args(None, None, Some(&id)), &c)).unwrap();
        assert_eq!(gone, format!("Pengingat {id} dihapus"));
        assert_eq!(block(run_reminders(&c)).unwrap(), "Tidak ada pengingat aktif");
        assert_eq!(
            block(run_remind(&remind_args(None, None, Some(&id)), &c)).unwrap_err(),
            format!("Pengingat {id} tidak ditemukan")
        );
    }

    fn add_cmd(title: &str, cwd: &std::path::Path) -> QueueCmd {
        QueueCmd::Add {
            title: title.into(),
            prompt: "balas OK lalu berhenti".into(),
            session: "hs-p2c".into(),
            cwd: cwd.to_string_lossy().into_owned(),
            branch: None,
            agent: "claude".into(),
            persona: None,
        }
    }

    #[test]
    fn cli_queue_without_gui_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let out = block(run_queue(add_cmd("satu", dir.path()), &c)).unwrap();
        let f: queue::QueueFile = read_json(&dir.path().join(queue::QUEUE_FILE)).unwrap();
        let id = f.tasks[0].id.clone();
        assert_eq!(out, format!("Task {id} masuk antrian (posisi 1)"));
        let out2 = block(run_queue(add_cmd("dua", dir.path()), &c)).unwrap();
        assert!(out2.ends_with("(posisi 2)"), "{out2}");
        let list = block(run_queue(QueueCmd::List, &c)).unwrap();
        assert!(list.starts_with(&format!("{id}  antre  satu\n")), "{list}");
        assert_eq!(block(run_queue(QueueCmd::Cancel { id: id.clone() }, &c)).unwrap(), format!("Task {id} dibatalkan"));
        assert_eq!(block(run_queue(QueueCmd::Cancel { id: "tx".into() }, &c)).unwrap_err(), "Task tx tidak ditemukan");
        assert!(block(run_queue(add_cmd(" ", dir.path()), &c)).is_err());
    }

    #[test]
    fn cli_queue_through_gui() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let q = crate::queue::scheduler::QueueService::new(dir.path(), Arc::new(crate::reminders::scheduler::NullEmitter));
        block(async {
            let _srv = spawn_server(c.control.clone(), Arc::new(AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: Some(q.clone()), studio: None, caller_lookup: None, teams: None, favorites: None }));
            let out = run_queue(add_cmd("satu", dir.path()), &c).await.unwrap();
            assert!(out.ends_with("masuk antrian (posisi 1)"), "{out}");
            let id = q.snapshot().tasks[0].id.clone();
            q.update(|f| f.tasks[0].state = queue::TaskState::Active).unwrap();
            assert_eq!(run_queue(QueueCmd::Cancel { id: id.clone() }, &c).await.unwrap_err(), queue::RUNNING_MESSAGE);
            assert_eq!(run_queue(QueueCmd::List, &c).await.unwrap(), format!("{id}  jalan  satu"));
        });
    }

    #[test]
    fn cli_queue_uses_the_file_when_the_gui_runs_without_a_queue() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        block(async {
            let _srv = spawn_server(c.control.clone(), Arc::new(AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }));
            assert!(control::connect(&c.control).await.is_some());
            let out = run_queue(add_cmd("satu", dir.path()), &c).await.unwrap();
            assert!(out.ends_with("(posisi 1)"), "{out}");
            assert!(run_queue(QueueCmd::List, &c).await.unwrap().contains("  antre  satu"));
        });
        let f: queue::QueueFile = read_json(&dir.path().join(queue::QUEUE_FILE)).unwrap();
        assert_eq!(f.tasks.len(), 1);
    }

    #[test]
    fn cli_remind_errors() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        assert!(block(run_remind(&remind_args(None, Some("m"), None), &c)).is_err());
        assert!(block(run_remind(&remind_args(Some("besok"), Some("m"), None), &c)).is_err());
    }

    #[test]
    fn cli_remind_through_gui() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        block(async {
            let _srv = spawn_server(c.control.clone(), Arc::new(AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }));
            assert!(control::connect(&c.control).await.is_some(), "GUI path must be used");
            let out = run_remind(&remind_args(Some("+1h"), Some("rapat"), None), &c).await.unwrap();
            assert!(out.starts_with("Pengingat dijadwalkan ") && out.contains(": rapat (id r"), "{out}");
            let list = run_reminders(&c).await.unwrap();
            assert_eq!(list.lines().count(), 1);
            let id = list.split("  ").next().unwrap().to_string();
            assert_eq!(
                run_remind(&remind_args(None, None, Some(&id)), &c).await.unwrap(),
                format!("Pengingat {id} dihapus")
            );
            assert!(run_remind(&remind_args(None, None, Some(&id)), &c).await.is_err());
        });
        let f: store::ReminderFile = read_json(&dir.path().join(REMINDERS_FILE)).unwrap();
        assert!(f.reminders.is_empty());
    }
}
