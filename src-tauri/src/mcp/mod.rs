//! Minimal MCP server over stdio: newline-delimited JSON-RPC 2.0. Hand-written instead of
//! an SDK crate to keep the per-agent process small. stdout carries protocol messages only;
//! logs go to stderr.

pub mod agents;
pub mod team_tools;
pub mod tools;

pub use tools::McpCtx;

use crate::control::read_line_capped;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinSet;

const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const LATEST: &str = "2025-06-18";
/// Tool calls are small; this only bounds memory.
const MAX_MESSAGE: usize = 1024 * 1024;
/// Tool calls running at once; more get an error reply. Calls run in their own tasks so a
/// long `wait_for_capacity` does not hold up pings or other tools.
const MAX_INFLIGHT: usize = 16;
/// At end of input, running calls get this long to answer before they are dropped.
const DRAIN: Duration = Duration::from_secs(5);

pub async fn serve_stdio(ctx: McpCtx) -> Result<(), String> {
    serve(ctx, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
}

fn is_tool_call(line: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(line).ok()?;
    (v.get("method").and_then(Value::as_str) == Some("tools/call") && v.get("id").is_some())
        .then(|| v.get("id").cloned().unwrap_or(Value::Null))
}

/// Responses may leave out of order (tool calls run concurrently); ids correlate them.
pub async fn serve<R, W>(ctx: McpCtx, mut reader: R, writer: W) -> Result<(), String>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let ctx = Arc::new(ctx);
    let writer = Arc::new(Mutex::new(writer));
    let inflight = Arc::new(Semaphore::new(MAX_INFLIGHT));
    let mut tasks = JoinSet::new();
    let mut buf = Vec::new();
    loop {
        while tasks.try_join_next().is_some() {}
        let line = match read_line_capped(&mut reader, &mut buf, MAX_MESSAGE).await {
            Ok(Some(l)) => l,
            Ok(None) => break,
            Err(e) => {
                eprintln!("adinverse-studio mcp: {e}");
                if e.get_ref().is_some_and(|i| i.is::<crate::control::LineTooLong>()) {
                    discard_line(&mut reader).await;
                }
                let msg = rpc_error(Value::Null, -32700, "pesan terlalu besar atau tidak valid");
                send(&mut *writer.lock().await, &msg).await?;
                continue;
            }
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(id) = is_tool_call(line) {
            let Ok(permit) = inflight.clone().try_acquire_owned() else {
                let msg = rpc_error(id, -32000, "terlalu banyak permintaan berjalan");
                send(&mut *writer.lock().await, &msg).await?;
                continue;
            };
            let (line, ctx, writer) = (line.to_string(), ctx.clone(), writer.clone());
            tasks.spawn(async move {
                if let Some(reply) = handle_line(&line, &ctx).await
                    && let Err(e) = send(&mut *writer.lock().await, &reply).await
                {
                    eprintln!("adinverse-studio mcp: {e}");
                }
                drop(permit);
            });
            continue;
        }
        if let Some(reply) = handle_line(line, &ctx).await {
            send(&mut *writer.lock().await, &reply).await?;
        }
    }
    let _ = tokio::time::timeout(DRAIN, async { while tasks.join_next().await.is_some() {} }).await;
    tasks.abort_all();
    Ok(())
}

/// Drops input up to and including the next `\n`, so one oversized message yields one error.
async fn discard_line<R: AsyncBufRead + Unpin>(reader: &mut R) {
    loop {
        let Ok(chunk) = reader.fill_buf().await else { return };
        if chunk.is_empty() {
            return;
        }
        match chunk.iter().position(|b| *b == b'\n') {
            Some(i) => {
                reader.consume(i + 1);
                return;
            }
            None => {
                let n = chunk.len();
                reader.consume(n);
            }
        }
    }
}

async fn send<W: AsyncWrite + Unpin>(w: &mut W, v: &Value) -> Result<(), String> {
    let mut s = v.to_string();
    s.push('\n');
    w.write_all(s.as_bytes()).await.map_err(|e| e.to_string())?;
    w.flush().await.map_err(|e| e.to_string())
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Reply for one incoming line; `None` for notifications and responses.
async fn handle_line(line: &str, ctx: &McpCtx) -> Option<Value> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(rpc_error(Value::Null, -32700, "JSON tidak valid")),
    };
    if !msg.is_object() {
        // Batches (arrays) and scalars are not supported.
        return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
    }
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        // A response to us (we never send requests) or garbage.
        return msg.get("id").filter(|_| msg.get("result").is_none() && msg.get("error").is_none())
            .map(|id| rpc_error(id.clone(), -32600, "permintaan tidak valid"));
    };
    // No id = notification: never answered.
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let version = SUPPORTED.iter().find(|v| **v == asked).copied().unwrap_or(LATEST);
            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "adinverse-studio", "version": env!("CARGO_PKG_VERSION") },
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tools::tool_list() })),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(rpc_error(id, -32602, "nama tool wajib"));
            };
            let args = params.get("arguments").cloned().unwrap_or(Value::Null);
            let (text, is_error) = match tools::call(name, args, ctx).await {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            rpc_result(id, json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        _ => rpc_error(id, -32601, "metode tidak dikenal"),
    })
}

/// The executable registered for `claude mcp add`, and a note for the user when it is not
/// the light console binary.
#[derive(Debug, PartialEq)]
pub struct McpCommand {
    pub path: std::path::PathBuf,
    pub note: Option<String>,
}

fn cli_name(windows: bool) -> &'static str {
    if windows { "adinverse-studio-cli.exe" } else { "adinverse-studio-cli" }
}

/// Chooses the executable to register: the console binary `adinverse-studio-cli` next to the GUI
/// (Linux `/usr/bin` or the GUI's folder, macOS `Contents/MacOS`, Windows the install
/// folder). AppImage: `current_exe()` is a temporary mount, so only a CLI next to
/// `$APPIMAGE` counts, else the AppImage itself. Without the CLI, Linux and macOS fall back to
/// the GUI binary (heavier, with a note); Windows cannot (the GUI exe has no stdio).
fn choose_command_path(
    exe: &std::path::Path,
    appimage: Option<&str>,
    windows: bool,
    is_file: impl Fn(&std::path::Path) -> bool,
) -> Result<McpCommand, String> {
    let name = cli_name(windows);
    let heavier = "MCP memakai binary aplikasi GUI (lebih berat)";
    if !windows
        && let Some(img) = appimage.filter(|a| !a.is_empty()).map(std::path::Path::new).filter(|a| is_file(a))
    {
        let cli = img.with_file_name(name);
        if is_file(&cli) {
            return Ok(McpCommand { path: cli, note: None });
        }
        return Ok(McpCommand {
            path: img.to_path_buf(),
            note: Some(format!("{name} tidak ada di samping AppImage; {heavier}. Taruh {name} di {} lalu pasang ulang.", cli.display())),
        });
    }
    let cli = exe.with_file_name(name);
    if is_file(&cli) {
        return Ok(McpCommand { path: cli, note: None });
    }
    if windows {
        return Err(format!("{name} tidak ditemukan. Jalankan manual: {}", claude_add_command_for(&cli, windows)));
    }
    Ok(McpCommand { path: exe.to_path_buf(), note: Some(format!("{name} tidak ditemukan; {heavier}.")) })
}

pub fn mcp_command_path() -> Result<McpCommand, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    choose_command_path(&exe, std::env::var("APPIMAGE").ok().as_deref(), cfg!(windows), |p| p.is_file())
}

/// The manual Claude Code command shown when no usable command exists.
pub fn claude_add_command(exe: &std::path::Path) -> String {
    claude_add_command_for(exe, cfg!(windows))
}

fn claude_add_command_for(exe: &std::path::Path, windows: bool) -> String {
    format!("claude mcp add --scope user adinverse-studio -- {} mcp", agents::quote_path(exe, windows))
}

/// What the install dialog shows: the command each agent gets, and every agent's state.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAgents {
    pub command: String,
    /// The command is the heavier GUI binary, or why nothing can be installed.
    pub note: Option<String>,
    /// Set when no usable command exists (Windows without `adinverse-studio-cli.exe`).
    pub blocked: bool,
    pub agents: Vec<agents::AgentState>,
}

fn command_for_agents() -> Result<(std::path::PathBuf, Option<String>, bool), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(match mcp_command_path() {
        Ok(c) => (c.path, c.note, false),
        Err(e) => (exe.with_file_name(cli_name(cfg!(windows))), Some(e), true),
    })
}

/// Detects the supported agents within [`agents::DETECT_BUDGET`]. Blocking.
pub fn detect_agents() -> Result<McpAgents, String> {
    let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
    let (cmd, note, blocked) = command_for_agents()?;
    let runner = agents::SystemRunner::new(home.clone());
    // The budget starts once the login environment is read, so a slow shell rc does not eat it.
    let deadline = std::time::Instant::now() + agents::DETECT_BUDGET;
    let ctx = agents::Ctx::new(home, &runner, cmd.clone(), deadline);
    let list = agents::detect_all(&ctx);
    Ok(McpAgents { command: cmd.to_string_lossy().into_owned(), note, blocked, agents: list })
}

/// Installs or removes the server per change, in order. Blocking.
pub fn apply_agents(changes: &[agents::Change]) -> Result<Vec<agents::ChangeResult>, String> {
    let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
    let (cmd, note, blocked) = command_for_agents()?;
    let runner = agents::SystemRunner::new(home.clone());
    let ctx = agents::Ctx::new(home, &runner, cmd, std::time::Instant::now() + agents::APPLY_TIMEOUT);
    Ok(agents::apply_all_or_block(&ctx, changes, blocked.then(|| note.unwrap_or_default())))
}

/// Moves the legacy `herdr-shell` entries to `adinverse-studio` in every agent that has one.
/// Blocking. Errors when no usable command path exists (nothing is touched then).
pub fn migrate_legacy_entries() -> Result<Vec<agents::ChangeResult>, String> {
    let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
    let (cmd, note, blocked) = command_for_agents()?;
    if blocked {
        return Err(note.unwrap_or_default());
    }
    let runner = agents::SystemRunner::new(home.clone());
    let ctx = agents::Ctx::new(home, &runner, cmd, std::time::Instant::now() + agents::APPLY_TIMEOUT);
    let legacy = ctx.for_server(agents::LEGACY_SERVER);
    Ok(agents::migrate_legacy(&ctx, &legacy))
}

/// Whether the MCP migration is final: a failure that may pass on a retry (timeout, spawn
/// error) leaves it open for the next start; definite failures are reported once and closed.
pub fn migration_final(results: &[agents::ChangeResult]) -> bool {
    !results.iter().any(|r| !r.ok && r.transient)
}

/// The notification after the MCP migration: `(title, body)`, or `None` when nothing happened.
pub fn migration_notice(results: &[agents::ChangeResult]) -> Option<(String, String)> {
    let label = |id: &str| agents::agent(id).map_or(id.to_string(), |a| a.label.to_string());
    let moved: Vec<String> = results.iter().filter(|r| r.ok).map(|r| label(&r.id)).collect();
    let mut lines = Vec::new();
    if !moved.is_empty() {
        lines.push(format!("Data dan MCP ({}) sudah dipindah. Herdr Shell lama boleh di-uninstall bila masih terpasang.", moved.join(", ")));
    }
    for r in results.iter().filter(|r| !r.ok) {
        lines.push(format!("Gagal: {} \u{2014} {}", label(&r.id), r.message));
    }
    (!lines.is_empty()).then(|| ("Pindah dari Herdr Shell".to_string(), lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::store::Origin;
    use tokio::io::AsyncReadExt;

    fn ctx(dir: &std::path::Path) -> McpCtx {
        McpCtx { data_dir: dir.to_path_buf(), control: "nope".into(), origin: Origin::default(), fake_avail_mb: None, cwd: None }
    }

    async fn run(input: &str, dir: &std::path::Path) -> Vec<Value> {
        let (mut client_w, server_r) = tokio::io::duplex(64 * 1024);
        let (server_w, mut client_r) = tokio::io::duplex(64 * 1024);
        let input = input.to_string();
        // Written concurrently: the input may exceed the pipe buffer.
        tokio::spawn(async move {
            client_w.write_all(input.as_bytes()).await.unwrap();
        });
        serve(ctx(dir), BufReader::new(server_r), server_w).await.unwrap();
        let mut out = String::new();
        client_r.read_to_string(&mut out).await.unwrap();
        out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn command_path_chooser() {
        use std::collections::HashSet;
        use std::path::{Path, PathBuf};
        let files = |list: &[&str]| -> HashSet<PathBuf> { list.iter().map(PathBuf::from).collect() };
        let pick = |exe: &str, img: Option<&str>, win: bool, present: &HashSet<PathBuf>| {
            choose_command_path(Path::new(exe), img, win, |p| present.contains(p))
        };
        let cli = |p: &str| McpCommand { path: PathBuf::from(p), note: None };

        // Linux package: /usr/bin/adinverse-studio-cli next to the GUI.
        let deb = files(&["/usr/bin/adinverse-studio", "/usr/bin/adinverse-studio-cli"]);
        assert_eq!(pick("/usr/bin/adinverse-studio", None, false, &deb).unwrap(), cli("/usr/bin/adinverse-studio-cli"));
        // macOS bundle.
        let mac = files(&["/Applications/H.app/Contents/MacOS/adinverse-studio-cli"]);
        assert_eq!(
            pick("/Applications/H.app/Contents/MacOS/adinverse-studio", None, false, &mac).unwrap(),
            cli("/Applications/H.app/Contents/MacOS/adinverse-studio-cli")
        );
        // Windows install folder.
        let win = files(&["C:/app/adinverse-studio-cli.exe"]);
        assert_eq!(pick("C:/app/adinverse-studio.exe", None, true, &win).unwrap(), cli("C:/app/adinverse-studio-cli.exe"));
        let e = pick("C:/app/adinverse-studio.exe", None, true, &files(&[])).unwrap_err();
        assert!(e.contains("Jalankan manual: claude mcp add") && e.contains("adinverse-studio-cli.exe"), "{e}");

        // Linux/macOS without the CLI: the GUI binary, with a note.
        let gui = pick("/opt/h/adinverse-studio", None, false, &files(&[])).unwrap();
        assert_eq!(gui.path, Path::new("/opt/h/adinverse-studio"));
        assert!(gui.note.unwrap().contains("lebih berat"));

        // AppImage: the CLI next to $APPIMAGE, never the one inside the temporary mount.
        let mount = "/tmp/.mount_abc/usr/bin/adinverse-studio";
        let img = "/home/u/Apps/Herdr.AppImage";
        let both = files(&[img, "/home/u/Apps/adinverse-studio-cli", "/tmp/.mount_abc/usr/bin/adinverse-studio-cli"]);
        assert_eq!(pick(mount, Some(img), false, &both).unwrap(), cli("/home/u/Apps/adinverse-studio-cli"));
        let only_img = files(&[img, "/tmp/.mount_abc/usr/bin/adinverse-studio-cli"]);
        let r = pick(mount, Some(img), false, &only_img).unwrap();
        assert_eq!(r.path, Path::new(img));
        assert!(r.note.unwrap().contains("/home/u/Apps/adinverse-studio-cli"));
        // $APPIMAGE unset, empty or missing: an ordinary install.
        let plain = files(&["/tmp/.mount_abc/usr/bin/adinverse-studio-cli"]);
        assert_eq!(pick(mount, Some("/nonexistent/H.AppImage"), false, &plain).unwrap(), cli("/tmp/.mount_abc/usr/bin/adinverse-studio-cli"));
        assert_eq!(pick(mount, Some(""), false, &plain).unwrap(), cli("/tmp/.mount_abc/usr/bin/adinverse-studio-cli"));
        // Windows ignores $APPIMAGE.
        assert_eq!(pick("C:/app/adinverse-studio.exe", Some(img), true, &win).unwrap(), cli("C:/app/adinverse-studio-cli.exe"));
    }

    #[tokio::test]
    async fn oversized_line_gives_one_error_and_batches_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let big = "x".repeat(MAX_MESSAGE + 10);
        let input = format!(
            "{big}\n[{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}}]\n42\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}}\n"
        );
        let out = run(&input, dir.path()).await;
        assert_eq!(out.len(), 4, "{out:?}");
        assert_eq!(out[0]["error"]["code"], -32700);
        assert_eq!(out[1]["error"]["code"], -32600);
        assert!(out[1]["id"].is_null());
        assert_eq!(out[2]["error"]["code"], -32600);
        assert_eq!(out[3]["id"], 2);
    }

    #[tokio::test]
    async fn initialize_echoes_supported_versions_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut input = String::new();
        for v in ["2025-06-18", "2025-03-26", "2024-11-05", "2099-01-01"] {
            input += &format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{\"protocolVersion\":\"{v}\"}}}}\n"
            );
        }
        input += "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"initialize\",\"params\":{}}\n";
        let out = run(&input, dir.path()).await;
        let got: Vec<_> = out.iter().map(|o| o["result"]["protocolVersion"].as_str().unwrap()).collect();
        assert_eq!(got, ["2025-06-18", "2025-03-26", "2024-11-05", "2025-06-18", "2025-06-18"]);
    }

    #[tokio::test]
    async fn ping_answered_while_wait_for_capacity_pending() {
        let dir = tempfile::tempdir().unwrap();
        let (mut client_w, server_r) = tokio::io::duplex(64 * 1024);
        let (server_w, client_r) = tokio::io::duplex(64 * 1024);
        let c = McpCtx { fake_avail_mb: Some(3000), ..ctx(dir.path()) };
        let srv = tokio::spawn(serve(c, BufReader::new(server_r), server_w));
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"wait_for_capacity","arguments":{"expect_mb":2000,"timeout_s":600}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_reminders","arguments":{}}}"#,
        ]
        .join("\n")
            + "\n";
        client_w.write_all(input.as_bytes()).await.unwrap();
        let mut lines = BufReader::new(client_r).lines();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let l = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await.unwrap().unwrap().unwrap();
            ids.push(serde_json::from_str::<Value>(&l).unwrap()["id"].as_u64().unwrap());
        }
        ids.sort();
        assert_eq!(ids, [2, 3], "ping and a quick tool answered while the wait runs");
        srv.abort();
    }

    #[tokio::test]
    async fn tool_calls_beyond_the_limit_get_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let (mut client_w, server_r) = tokio::io::duplex(256 * 1024);
        let (server_w, client_r) = tokio::io::duplex(64 * 1024);
        let c = McpCtx { fake_avail_mb: Some(3000), ..ctx(dir.path()) };
        let srv = tokio::spawn(serve(c, BufReader::new(server_r), server_w));
        let mut input = String::new();
        for id in 1..=MAX_INFLIGHT + 1 {
            input += &format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"wait_for_capacity\",\"arguments\":{{\"expect_mb\":1,\"timeout_s\":600}}}}}}\n"
            );
        }
        client_w.write_all(input.as_bytes()).await.unwrap();
        let mut lines = BufReader::new(client_r).lines();
        let l = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await.unwrap().unwrap().unwrap();
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["id"], MAX_INFLIGHT + 1);
        assert_eq!(v["error"]["code"], -32000);
        srv.abort();
    }

    #[test]
    fn add_command_quotes_path() {
        let c = claude_add_command(std::path::Path::new("/opt/my app/adinverse-studio"));
        assert_eq!(c, "claude mcp add --scope user adinverse-studio -- '/opt/my app/adinverse-studio' mcp");
        assert!(claude_add_command(std::path::Path::new("/usr/bin/h")).ends_with("-- /usr/bin/h mcp"));
    }

    #[tokio::test]
    async fn stdio_initialize_and_list_tools() {
        let dir = tempfile::tempdir().unwrap();
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#,
            "not json",
        ]
        .join("\n")
            + "\n";
        let out = run(&input, dir.path()).await;
        assert_eq!(out.len(), 4, "{out:?}");
        assert_eq!(out[0]["result"]["serverInfo"]["name"], "adinverse-studio");
        assert_eq!(out[0]["result"]["protocolVersion"], "2025-06-18");
        let names: Vec<_> = out[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["acquire_slot", "auto_progress", "auto_set_items", "cancel_reminder", "cancel_task", "favorite_status", "lease_account", "list_leases", "list_queue", "list_reminders", "mark_done", "memory_status", "notify", "queue_task", "record_triage", "release_account", "release_by_holder", "release_slot", "remind", "renew_lease", "report_action", "report_task", "request_approval", "retire_assistant", "retire_senior", "send_message", "spawn_assistant", "spawn_senior", "team_config", "wait_for_capacity"]
        );
        assert_eq!(out[2]["error"]["code"], -32601);
        assert_eq!(out[3]["error"]["code"], -32700);
    }

    #[tokio::test]
    async fn tools_call_success_and_tool_error() {
        let dir = tempfile::tempdir().unwrap();
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"remind","arguments":{"message":"cek","at":"+10m"}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"remind","arguments":{"message":"cek","at":"nanti"}}}"#,
        ]
        .join("\n")
            + "\n";
        let mut out = run(&input, dir.path()).await;
        out.sort_by_key(|o| o["id"].as_u64());
        assert_eq!(out[0]["result"]["isError"], false);
        let text = out[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(serde_json::from_str::<Value>(text).unwrap()["id"].as_str().unwrap().starts_with('r'));
        assert_eq!(out[1]["result"]["isError"], true);
        assert!(!out[1]["result"]["content"][0]["text"].as_str().unwrap().is_empty());
    }

    #[test]
    fn migration_notice_lists_moved_and_failed() {
        use agents::ChangeResult as R;
        let r = |id: &str, ok, m: &str| R { id: id.into(), ok, message: m.into(), transient: false };
        assert_eq!(migration_notice(&[]), None);
        let (t, b) = migration_notice(&[r("claude", true, "Berhasil"), r("cursor", true, "Berhasil"), r("gemini", false, "boom")]).unwrap();
        assert_eq!(t, "Pindah dari Herdr Shell");
        assert_eq!(
            b,
            "Data dan MCP (Claude Code, Cursor) sudah dipindah. Herdr Shell lama boleh di-uninstall bila masih terpasang.\nGagal: Gemini CLI \u{2014} boom"
        );
        let (_, b) = migration_notice(&[r("codex", false, "x")]).unwrap();
        assert_eq!(b, "Gagal: Codex CLI \u{2014} x");
    }

    #[test]
    fn transient_failure_not_marked_done() {
        use agents::ChangeResult as R;
        let t = R { id: "claude".into(), ok: false, message: "claude tidak menjawab dalam 4 detik".into(), transient: true };
        let ok = R { id: "cursor".into(), ok: true, message: "Berhasil".into(), transient: false };
        assert!(!migration_final(&[ok, t]));
    }

    #[test]
    fn definite_failure_marked_done() {
        use agents::ChangeResult as R;
        let d = R { id: "gemini".into(), ok: false, message: agents::UNREADABLE.into(), transient: false };
        assert!(migration_final(&[d]));
        assert!(migration_final(&[]));
    }
}
