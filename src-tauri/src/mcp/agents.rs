//! Registers the `adinverse-studio` MCP server in coding-agent CLIs. One table entry per agent;
//! detection and changes go through the agent's own CLI when it has one, else through its
//! config file (only our entry is touched), else the user copies a snippet.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::Mutex;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SERVER: &str = "adinverse-studio";
/// The server name of the app this one replaces.
pub const LEGACY_SERVER: &str = "herdr-shell";
/// Placeholder for the server name in [`CliSpec`] words.
const SERVER_SLOT: &str = "{server}";
/// Whole detection, login shell included.
pub const DETECT_BUDGET: Duration = Duration::from_secs(8);
/// One detection probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
/// One install or uninstall command.
pub const APPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// Config files larger than this are not read.
const MAX_CONFIG: u64 = 4 * 1024 * 1024;
pub const UNREADABLE: &str = "Konfigurasi tidak bisa dibaca — ubah manual";
pub const INLINE_TOML: &str = "`mcp_servers` di config.toml ditulis sebagai inline table — ubah manual";
const OUTSIDE_HOME: &str = "File konfigurasi menunjuk ke luar folder home — ubah manual";

/// Result of one command run.
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Finds and runs agent CLIs. Tests use a fake.
pub trait Runner: Sync {
    fn which(&self, name: &str) -> Option<PathBuf>;
    /// Runs `program`. `env`, when given, is the whole environment of the child; otherwise the
    /// runner's own.
    fn run_env(&self, program: &Path, args: &[OsString], timeout: Duration, env: Option<&[(OsString, OsString)]>) -> Result<Output, String>;
    fn run(&self, program: &Path, args: &[OsString], timeout: Duration) -> Result<Output, String> {
        self.run_env(program, args, timeout, None)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Format {
    /// `{"mcpServers": {"adinverse-studio": {"command", "args"}}}` (Cursor, Gemini, most others).
    McpServers,
    /// opencode: `{"mcp": {"adinverse-studio": {"type": "local", "command": [..], "enabled": true}}}`.
    Opencode,
    /// Codex `config.toml`: `[mcp_servers.adinverse-studio]`.
    CodexToml,
}

/// What the agent's CLI says about our server.
#[derive(Debug, PartialEq)]
pub enum Probe {
    /// Registered; the registered command line when it could be read.
    Installed(Option<String>),
    Absent,
    Failed(String),
}

pub struct CliSpec {
    pub get: &'static [&'static str],
    /// Followed by the command path and `mcp`.
    pub add: &'static [&'static str],
    pub remove: &'static [&'static str],
    pub parse_get: fn(&Output) -> Probe,
    /// Removal in the scope `get` reported (`{scope}` is replaced), when `remove` missed it.
    pub remove_scoped: &'static [&'static str],
    pub scope_of: Option<fn(&Output) -> Option<&'static str>>,
}

pub struct FileSpec {
    /// Paths relative to home; the first existing one is used, else the first.
    pub rels: &'static [&'static str],
    pub format: Format,
}

pub struct Agent {
    pub id: &'static str,
    pub label: &'static str,
    pub bin: &'static str,
    /// Config folders relative to home; one existing counts as "installed agent".
    pub dirs: &'static [&'static str],
    pub cli: Option<CliSpec>,
    pub file: Option<FileSpec>,
}

pub static AGENTS: &[Agent] = &[
    Agent {
        id: "claude",
        label: "Claude Code",
        bin: "claude",
        dirs: &[".claude"],
        cli: Some(CliSpec {
            get: &["mcp", "get", SERVER_SLOT],
            add: &["mcp", "add", "--scope", "user", SERVER_SLOT, "--"],
            remove: &["mcp", "remove", "--scope", "user", SERVER_SLOT],
            parse_get: parse_claude_get,
            remove_scoped: &["mcp", "remove", "--scope", "{scope}", SERVER_SLOT],
            scope_of: Some(claude_scope),
        }),
        file: None,
    },
    Agent {
        id: "codex",
        label: "Codex CLI",
        bin: "codex",
        dirs: &[".codex"],
        cli: Some(CliSpec {
            get: &["mcp", "get", SERVER_SLOT, "--json"],
            add: &["mcp", "add", SERVER_SLOT, "--"],
            remove: &["mcp", "remove", SERVER_SLOT],
            parse_get: parse_codex_get,
            remove_scoped: &[],
            scope_of: None,
        }),
        file: Some(FileSpec { rels: &[".codex/config.toml"], format: Format::CodexToml }),
    },
    Agent {
        id: "gemini",
        label: "Gemini CLI",
        bin: "gemini",
        dirs: &[".gemini"],
        cli: None,
        file: Some(FileSpec { rels: &[".gemini/settings.json"], format: Format::McpServers }),
    },
    Agent {
        id: "opencode",
        label: "opencode",
        bin: "opencode",
        dirs: &[".config/opencode"],
        cli: None,
        file: Some(FileSpec {
            rels: &[".config/opencode/opencode.json", ".config/opencode/opencode.jsonc"],
            format: Format::Opencode,
        }),
    },
    Agent {
        id: "cursor",
        label: "Cursor",
        bin: "cursor-agent",
        dirs: &[".cursor"],
        cli: None,
        file: Some(FileSpec { rels: &[".cursor/mcp.json"], format: Format::McpServers }),
    },
    manual("copilot", "GitHub Copilot CLI", "copilot"),
    manual("amp", "Amp", "amp"),
    manual("droid", "Factory Droid", "droid"),
    manual("kiro", "Kiro", "kiro-cli"),
    manual("cline", "Cline", "cline"),
    manual("kimi", "Kimi CLI", "kimi"),
    manual("grok", "Grok CLI", "grok"),
];

const fn manual(id: &'static str, label: &'static str, bin: &'static str) -> Agent {
    Agent { id, label, bin, dirs: &[], cli: None, file: None }
}

pub fn agent(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Installed,
    Missing,
    NotFound,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Via {
    Cli,
    File,
    None,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentState {
    pub id: String,
    pub label: String,
    pub status: Status,
    pub via: Via,
    pub detail: String,
    /// What a user pastes to set it up by hand.
    pub snippet: String,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub install: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChangeResult {
    pub id: String,
    pub ok: bool,
    pub message: String,
    /// The failure may pass on a retry (timeout, spawn error); set by [`migrate_legacy`] only.
    #[serde(skip)]
    pub transient: bool,
}

/// Whether an error message comes from a command that timed out or did not start, as
/// [`SystemRunner`] words them, rather than from the agent rejecting the change.
pub fn is_transient_error(message: &str) -> bool {
    message.contains(" tidak menjawab dalam ") || message.contains("Gagal menjalankan ")
}

/// One writer at a time: the install dialog and the background migration edit the same files.
static APPLY_LOCK: Mutex<()> = Mutex::new(());

fn apply_guard() -> std::sync::MutexGuard<'static, ()> {
    APPLY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shared by every agent in one detection or apply run.
pub struct Ctx<'a> {
    pub home: PathBuf,
    pub runner: &'a dyn Runner,
    /// The executable registered as the MCP server.
    pub cmd: PathBuf,
    pub deadline: Instant,
    /// The server name this run detects, installs or removes.
    pub server: &'a str,
    /// Whole environment for agent CLI runs; `None` keeps the runner's own.
    pub env: Option<Vec<(OsString, OsString)>>,
}

impl<'a> Ctx<'a> {
    pub fn new(home: PathBuf, runner: &'a dyn Runner, cmd: PathBuf, deadline: Instant) -> Self {
        Self { home, runner, cmd, deadline, server: SERVER, env: None }
    }

    /// The same context running agent CLIs with `env`.
    pub fn with_env(&self, env: Vec<(OsString, OsString)>) -> Ctx<'a> {
        Ctx { env: Some(env), ..self.with_deadline(self.deadline) }
    }

    /// The same context with another deadline.
    pub fn with_deadline(&self, deadline: Instant) -> Ctx<'a> {
        Ctx { home: self.home.clone(), runner: self.runner, cmd: self.cmd.clone(), deadline, server: self.server, env: self.env.clone() }
    }

    /// The same context for another server name.
    pub fn for_server(&self, server: &'a str) -> Ctx<'a> {
        Ctx { home: self.home.clone(), runner: self.runner, cmd: self.cmd.clone(), deadline: self.deadline, server, env: self.env.clone() }
    }

    fn probe_timeout(&self) -> Duration {
        PROBE_TIMEOUT.min(self.deadline.saturating_duration_since(Instant::now()))
    }
}

/// How an agent is reached on this machine.
enum Method {
    Cli(PathBuf),
    File(PathBuf),
    Manual,
    NotFound,
}

fn config_file(ctx: &Ctx, f: &FileSpec) -> PathBuf {
    f.rels.iter().map(|r| ctx.home.join(r)).find(|p| p.exists()).unwrap_or_else(|| ctx.home.join(f.rels[0]))
}

fn method(a: &Agent, ctx: &Ctx) -> Method {
    let bin = ctx.runner.which(a.bin);
    if let (Some(_), Some(b)) = (&a.cli, &bin) {
        return Method::Cli(b.clone());
    }
    let dir_exists = a.dirs.iter().any(|d| ctx.home.join(d).is_dir());
    if let Some(f) = &a.file
        && (bin.is_some() || dir_exists)
    {
        return Method::File(config_file(ctx, f));
    }
    if (a.cli.is_none() && a.file.is_none()) || dir_exists {
        return Method::Manual;
    }
    Method::NotFound
}

/// Quotes a path for the user's shell: POSIX quoting, or double quotes on Windows (cmd and
/// PowerShell both accept them; Windows paths cannot contain `"`).
pub fn quote_path(p: &Path, windows: bool) -> String {
    let s = p.to_string_lossy();
    if windows { format!("\"{s}\"") } else { shell_words::quote(&s).into_owned() }
}

fn quote(p: &Path) -> String {
    quote_path(p, cfg!(windows))
}

/// Text to paste into the agent's own settings.
pub fn snippet(a: &Agent, cmd: &Path) -> String {
    let c = cmd.to_string_lossy();
    if let Some(cli) = &a.cli
        && a.file.is_none()
    {
        let mut s = String::from(a.bin);
        for w in cli.add {
            s.push(' ');
            s.push_str(if *w == SERVER_SLOT { SERVER } else { w });
        }
        return format!("{s} {} mcp", quote(cmd));
    }
    match a.file.as_ref().map(|f| f.format) {
        Some(Format::CodexToml) => {
            let mut doc = toml_edit::DocumentMut::new();
            set_toml_entry(&mut doc, SERVER, cmd).expect("fresh document");
            doc.to_string()
        }
        Some(Format::Opencode) => pretty(&json!({ "mcp": { SERVER: opencode_entry(&c) } })),
        _ => pretty(&json!({ "mcpServers": { SERVER: { "command": c, "args": ["mcp"] } } })),
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn opencode_entry(cmd: &str) -> Value {
    json!({ "type": "local", "command": [cmd, "mcp"], "enabled": true })
}

/// `claude mcp get adinverse-studio`: exit 0 lists the server, else "No MCP server named …".
pub fn parse_claude_get(o: &Output) -> Probe {
    if o.code == Some(0) {
        let field = |k: &str| {
            o.stdout.lines().map(str::trim).find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string())
        };
        let cmd = field("Command:").map(|c| match field("Args:").filter(|a| !a.is_empty()) {
            Some(a) => format!("{c} {a}"),
            None => c,
        });
        return Probe::Installed(cmd);
    }
    not_found_or_failed(o)
}

/// The scope from `claude mcp get`'s "Scope:" line ("Local config …", "Project config …").
pub fn claude_scope(o: &Output) -> Option<&'static str> {
    let line = o.stdout.lines().map(str::trim).find_map(|l| l.strip_prefix("Scope:"))?.trim().to_ascii_lowercase();
    ["local", "project", "user"].into_iter().find(|s| line.starts_with(s))
}

/// `codex mcp get adinverse-studio --json`: exit 0 prints the server as JSON.
pub fn parse_codex_get(o: &Output) -> Probe {
    if o.code == Some(0) {
        let v: Option<Value> = o.stdout.find('{').and_then(|i| serde_json::from_str(&o.stdout[i..]).ok());
        let cmd = v.as_ref().and_then(|v| {
            let t = v.get("transport")?;
            let mut s = t.get("command")?.as_str()?.to_string();
            for a in t.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                s.push(' ');
                s.push_str(a);
            }
            Some(s)
        });
        return Probe::Installed(cmd);
    }
    not_found_or_failed(o)
}

fn not_found_or_failed(o: &Output) -> Probe {
    if o.stdout.contains("No MCP server named") || o.stderr.contains("No MCP server named") {
        return Probe::Absent;
    }
    Probe::Failed(command_error(o))
}

/// First non-empty line of stderr (then stdout), else the exit code.
fn command_error(o: &Output) -> String {
    let line = o.stderr.lines().chain(o.stdout.lines()).map(str::trim).find(|l| !l.is_empty());
    match (line, o.code) {
        (Some(l), _) => l.to_string(),
        (None, Some(c)) => format!("keluar dengan kode {c}"),
        (None, None) => "dihentikan".into(),
    }
}

fn args(words: &[&str], server: &str) -> Vec<OsString> {
    words.iter().map(|w| OsString::from(if *w == SERVER_SLOT { server } else { w })).collect()
}

/// Detects one agent.
pub fn detect_one(a: &Agent, ctx: &Ctx) -> AgentState {
    let mut st = AgentState {
        id: a.id.into(),
        label: a.label.into(),
        status: Status::Missing,
        via: Via::None,
        detail: String::new(),
        snippet: snippet(a, &ctx.cmd),
        error: None,
    };
    match method(a, ctx) {
        Method::NotFound => {
            st.status = Status::NotFound;
            st.detail = format!("{} tidak ada di PATH", a.bin);
        }
        Method::Manual => {
            st.status = Status::Manual;
            st.detail = match ctx.runner.which(a.bin) {
                Some(p) => format!("{} — salin konfigurasi ke pengaturan MCP-nya", p.display()),
                None => format!("Salin konfigurasi ke pengaturan MCP {}", a.label),
            };
        }
        Method::Cli(bin) => {
            st.via = Via::Cli;
            let cli = a.cli.as_ref().expect("cli method");
            st.detail = format!("{} {}", bin.display(), args(cli.get, ctx.server).iter().map(|w| w.to_string_lossy()).collect::<Vec<_>>().join(" "));
            let probe = match ctx.runner.run_env(&bin, &args(cli.get, ctx.server), ctx.probe_timeout(), ctx.env.as_deref()) {
                Ok(o) => (cli.parse_get)(&o),
                Err(e) => Probe::Failed(e),
            };
            match probe {
                Probe::Installed(cmd) => {
                    st.status = Status::Installed;
                    if let Some(c) = cmd {
                        st.detail = c;
                    }
                }
                Probe::Absent => {}
                Probe::Failed(e) => st.error = Some(format!("Tidak bisa memeriksa: {e}")),
            }
        }
        Method::File(path) => {
            st.via = Via::File;
            st.detail = path.display().to_string();
            let format = a.file.as_ref().expect("file method").format;
            match read_config(&ctx.home, &path) {
                Ok(None) => {}
                Ok(Some(text)) => match has_entry_for(ctx.server, format, &text) {
                    Ok(true) => st.status = Status::Installed,
                    Ok(false) => {}
                    Err(e) => st.error = Some(e),
                },
                Err(e) => st.error = Some(e),
            }
        }
    }
    st
}

/// Detects every agent in parallel, within the context's deadline.
pub fn detect_all(ctx: &Ctx) -> Vec<AgentState> {
    std::thread::scope(|s| {
        let handles: Vec<_> = AGENTS.iter().map(|a| s.spawn(move || detect_one(a, ctx))).collect();
        handles.into_iter().zip(AGENTS).map(|(h, a)| h.join().unwrap_or_else(|_| failed_state(a, ctx))).collect()
    })
}

fn failed_state(a: &Agent, ctx: &Ctx) -> AgentState {
    AgentState {
        id: a.id.into(),
        label: a.label.into(),
        status: Status::Missing,
        via: Via::None,
        detail: String::new(),
        snippet: snippet(a, &ctx.cmd),
        error: Some("Gagal memeriksa".into()),
    }
}

/// Installs (`install`) or removes our entry for one agent.
pub fn apply_one(a: &Agent, ctx: &Ctx, install: bool) -> Result<(), String> {
    match method(a, ctx) {
        Method::NotFound => Err(format!("{} tidak ditemukan", a.label)),
        Method::Manual => Err("Perlu dipasang manual: salin konfigurasi".into()),
        Method::Cli(bin) => {
            let cli = a.cli.as_ref().expect("cli method");
            // Reinstall replaces a stale registration; the removal result does not matter.
            let removed = ctx.runner.run_env(&bin, &args(cli.remove, ctx.server), APPLY_TIMEOUT, ctx.env.as_deref());
            if !install {
                let o = removed?;
                if o.code == Some(0) {
                    return Ok(());
                }
                let Ok(g) = ctx.runner.run_env(&bin, &args(cli.get, ctx.server), PROBE_TIMEOUT, ctx.env.as_deref()) else { return Err(command_error(&o)) };
                // Already gone counts as removed.
                if (cli.parse_get)(&g) == Probe::Absent {
                    return Ok(());
                }
                // Registered in another scope (local / project): remove it there.
                let Some(scope) = cli.scope_of.and_then(|f| f(&g)) else { return Err(command_error(&o)) };
                let argv: Vec<OsString> =
                    args(cli.remove_scoped, ctx.server).into_iter().map(|w| if w == "{scope}" { OsString::from(scope) } else { w }).collect();
                if argv.is_empty() {
                    return Err(command_error(&o));
                }
                let o2 = ctx.runner.run_env(&bin, &argv, APPLY_TIMEOUT, ctx.env.as_deref())?;
                return if o2.code == Some(0) { Ok(()) } else { Err(command_error(&o2)) };
            }
            let mut argv = args(cli.add, ctx.server);
            argv.push(ctx.cmd.clone().into_os_string());
            argv.push("mcp".into());
            let o = ctx.runner.run_env(&bin, &argv, APPLY_TIMEOUT, ctx.env.as_deref())?;
            if o.code == Some(0) { Ok(()) } else { Err(command_error(&o)) }
        }
        Method::File(path) => {
            let format = a.file.as_ref().expect("file method").format;
            edit_config(ctx, &path, format, install)
        }
    }
}

const CLAUDE_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

/// Environment for running `claude` against config dir `dir`: the default `~/.claude` needs no
/// `CLAUDE_CONFIG_DIR` (and drops an inherited one); another dir sets it.
pub fn claude_env_for(dir: &Path, home: &Path, base: &[(OsString, OsString)]) -> Vec<(OsString, OsString)> {
    let mut env: Vec<_> = base.iter().filter(|(k, _)| k != CLAUDE_DIR_VAR).cloned().collect();
    if !crate::studio::config_dirs::is_default_dir(home, dir) {
        env.push((CLAUDE_DIR_VAR.into(), dir.as_os_str().to_os_string()));
    }
    env
}

/// Process environment with `login` laid over it: a login value wins, process-only vars survive,
/// so an empty or failed login read still leaves PATH/HOME for the child.
pub(crate) fn layered_env(login: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let mut env: Vec<_> = std::env::vars_os().filter(|(k, _)| !login.iter().any(|(l, _)| l == k)).collect();
    env.extend(login);
    env
}

/// Detects and then installs (`install`) or removes our MCP entry in Claude Code's config dir `dir`.
pub fn apply_claude_in_dir(dir: &Path, ctx: &Ctx, install: bool) -> Result<(), String> {
    let base = ctx.env.clone().unwrap_or_else(|| layered_env(login_env()));
    let ctx = ctx.with_env(claude_env_for(dir, &ctx.home, &base));
    let a = agent("claude").ok_or("agent claude tidak ada")?;
    let st = detect_one(a, &ctx);
    if st.status == Status::NotFound {
        return Err(format!("{} tidak ditemukan", a.label));
    }
    apply_one(a, &ctx, install)
}

/// Like [`apply_all`], but with `blocked` (no usable command) installs fail with that reason
/// while removals still run: they do not need the command path.
pub fn apply_all_or_block(ctx: &Ctx, changes: &[Change], blocked: Option<String>) -> Vec<ChangeResult> {
    let _guard = apply_guard();
    let Some(reason) = blocked else { return apply_changes(ctx, changes) };
    changes
        .iter()
        .map(|c| {
            if c.install {
                ChangeResult { id: c.id.clone(), ok: false, message: reason.clone(), transient: false }
            } else {
                apply_changes(ctx, std::slice::from_ref(c)).remove(0)
            }
        })
        .collect()
}

/// Applies changes one by one; every change gets a result.
pub fn apply_all(ctx: &Ctx, changes: &[Change]) -> Vec<ChangeResult> {
    let _guard = apply_guard();
    apply_changes(ctx, changes)
}

fn apply_changes(ctx: &Ctx, changes: &[Change]) -> Vec<ChangeResult> {
    changes
        .iter()
        .map(|c| {
            let r = match agent(&c.id) {
                Some(a) => apply_one(a, ctx, c.install),
                None => Err("agent tidak dikenal".into()),
            };
            match r {
                Ok(()) => ChangeResult { id: c.id.clone(), ok: true, message: "Berhasil".into(), transient: false },
                Err(e) => ChangeResult { id: c.id.clone(), ok: false, message: e, transient: false },
            }
        })
        .collect()
}

/// Moves our entry from the legacy server name to the current one, per agent. Only agents
/// whose legacy entry is installed take part; the legacy entry goes only after the new one
/// was written. `ctx_legacy` is the same context with `server` set to [`LEGACY_SERVER`].
pub fn migrate_legacy(ctx_new: &Ctx, ctx_legacy: &Ctx) -> Vec<ChangeResult> {
    let _guard = apply_guard();
    let mut out = Vec::new();
    for a in AGENTS {
        // Each agent gets its own time budget: a slow one must not starve the next.
        let deadline = Instant::now() + APPLY_TIMEOUT;
        let (new, legacy) = (ctx_new.with_deadline(deadline), ctx_legacy.with_deadline(deadline));
        let st = detect_one(a, &legacy);
        let fail = |message: String| ChangeResult {
            id: a.id.into(),
            ok: false,
            transient: is_transient_error(&message),
            message,
        };
        if st.status != Status::Installed {
            if let Some(e) = st.error {
                out.push(fail(e));
            }
            continue;
        }
        if let Err(e) = apply_one(a, &new, true) {
            out.push(fail(e));
            continue;
        }
        out.push(match apply_one(a, &legacy, false) {
            Ok(()) => ChangeResult { id: a.id.into(), ok: true, message: "Berhasil".into(), transient: false },
            Err(e) => fail(format!("Entri lama tidak terhapus: {e}")),
        });
    }
    out
}

// ---- config files ----

/// The real file to read or write: symlinks are followed only while they stay in home.
fn resolve_in_home(home: &Path, path: &Path) -> Result<PathBuf, String> {
    let home = dunce::canonicalize(home).map_err(|e| e.to_string())?;
    // Nearest existing ancestor decides for files that do not exist yet.
    let mut probe = path.to_path_buf();
    let mut tail = Vec::new();
    loop {
        if std::fs::symlink_metadata(&probe).is_ok() {
            break;
        }
        match (probe.file_name().map(|n| n.to_os_string()), probe.parent()) {
            (Some(n), Some(p)) => {
                tail.push(n);
                probe = p.to_path_buf();
            }
            _ => return Err(OUTSIDE_HOME.into()),
        }
    }
    let mut real = dunce::canonicalize(&probe).map_err(|_| OUTSIDE_HOME.to_string())?;
    if !real.starts_with(&home) {
        return Err(OUTSIDE_HOME.into());
    }
    for n in tail.into_iter().rev() {
        real.push(n);
    }
    Ok(real)
}

/// `Ok(None)` when the file does not exist.
fn read_config(home: &Path, path: &Path) -> Result<Option<String>, String> {
    let real = resolve_in_home(home, path)?;
    let meta = match std::fs::metadata(&real) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNREADABLE.into()),
    };
    if !meta.is_file() || meta.len() > MAX_CONFIG {
        return Err(UNREADABLE.into());
    }
    std::fs::read_to_string(&real).map(Some).map_err(|_| UNREADABLE.to_string())
}

fn parse_json(text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(UNREADABLE.into()),
    }
}

fn container(format: Format) -> &'static str {
    match format {
        Format::Opencode => "mcp",
        Format::CodexToml => "mcp_servers",
        Format::McpServers => "mcpServers",
    }
}

pub fn has_entry(format: Format, text: &str) -> Result<bool, String> {
    has_entry_for(SERVER, format, text)
}

pub fn has_entry_for(server: &str, format: Format, text: &str) -> Result<bool, String> {
    if let Format::CodexToml = format {
        let doc: toml_edit::DocumentMut = text.parse().map_err(|_| UNREADABLE.to_string())?;
        return Ok(doc.get(container(format)).and_then(|t| t.get(server)).is_some());
    }
    let m = parse_json(text)?;
    Ok(m.get(container(format)).and_then(|c| c.get(server)).is_some())
}

fn set_toml_entry(doc: &mut toml_edit::DocumentMut, server: &str, cmd: &Path) -> Result<(), String> {
    use toml_edit::{Array, Item, Table, value};
    let servers = doc.entry(container(Format::CodexToml)).or_insert_with(|| {
        let mut t = Table::new();
        t.set_implicit(true);
        Item::Table(t)
    });
    if servers.is_inline_table() {
        return Err(INLINE_TOML.into());
    }
    let servers = servers.as_table_mut().ok_or_else(|| UNREADABLE.to_string())?;
    let mut entry = Table::new();
    entry["command"] = value(cmd.to_string_lossy().as_ref());
    let mut a = Array::new();
    a.push("mcp");
    entry["args"] = value(a);
    servers.insert(server, Item::Table(entry));
    Ok(())
}

/// The new file text, or `None` when nothing changes.
pub fn edited_text(format: Format, text: &str, cmd: &Path, install: bool) -> Result<Option<String>, String> {
    edited_text_for(SERVER, format, text, cmd, install)
}

pub fn edited_text_for(
    server: &str,
    format: Format,
    text: &str,
    cmd: &Path,
    install: bool,
) -> Result<Option<String>, String> {
    if let Format::CodexToml = format {
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|_| UNREADABLE.to_string())?;
        if install {
            set_toml_entry(&mut doc, server, cmd)?;
        } else {
            let Some(servers) = doc.get_mut(container(format)) else { return Ok(None) };
            let servers = servers.as_table_like_mut().ok_or_else(|| UNREADABLE.to_string())?;
            if servers.remove(server).is_none() {
                return Ok(None);
            }
        }
        return Ok(Some(doc.to_string()));
    }
    let mut root = parse_json(text)?;
    let key = container(format);
    if install {
        let c = cmd.to_string_lossy();
        let entry = match format {
            Format::Opencode => opencode_entry(&c),
            _ => json!({ "command": c, "args": ["mcp"] }),
        };
        let servers = root.entry(key).or_insert_with(|| Value::Object(Map::new()));
        servers.as_object_mut().ok_or_else(|| UNREADABLE.to_string())?.insert(server.into(), entry);
    } else {
        let Some(servers) = root.get_mut(key) else { return Ok(None) };
        let servers = servers.as_object_mut().ok_or_else(|| UNREADABLE.to_string())?;
        if servers.shift_remove(server).is_none() {
            return Ok(None);
        }
    }
    let mut out = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    out.push('\n');
    Ok(Some(out))
}

fn edit_config(ctx: &Ctx, path: &Path, format: Format, install: bool) -> Result<(), String> {
    let real = resolve_in_home(&ctx.home, path)?;
    let old = read_config(&ctx.home, path)?;
    let Some(new) = edited_text_for(ctx.server, format, old.as_deref().unwrap_or(""), &ctx.cmd, install)? else {
        return Ok(());
    };
    if old.is_some() {
        backup_once(&real)?;
    }
    write_atomic(&real, new.as_bytes())
}

/// Keeps the file as it was before the first install: an existing backup is never replaced,
/// and a symlink at the backup path is removed instead of followed.
pub(crate) fn backup_once(real: &Path) -> Result<(), String> {
    let bak = backup_path(real);
    let fail = |e: std::io::Error| format!("Gagal membuat cadangan: {e}");
    match std::fs::symlink_metadata(&bak) {
        Ok(m) if m.is_file() => return Ok(()),
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&bak).map_err(fail)?,
        Ok(_) => return Err("Gagal membuat cadangan: jalur cadangan bukan berkas biasa".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(fail(e)),
    }
    std::fs::copy(real, &bak).map(|_| ()).map_err(fail)
}

pub fn backup_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".adinverse-studio.bak");
    PathBuf::from(s)
}

/// A fresh tmp file in the same folder (a leftover one, even a symlink, is removed first and
/// never followed), created 0600 on Unix, then the original's permissions, then rename.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or_else(|| "path tidak valid".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Gagal membuat folder: {e}"))?;
    let tmp = tmp_path(path);
    let res = (|| {
        match std::fs::remove_file(&tmp) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Gagal menulis konfigurasi: {e}"));
    }
    Ok(())
}

pub fn tmp_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".adinverse-studio.tmp");
    PathBuf::from(s)
}

// ---- the real runner ----

/// Runs agent CLIs directly (no shell) with the login shell's environment, so tools
/// installed through shell rc files are found like in a terminal.
pub struct SystemRunner {
    env: Vec<(OsString, OsString)>,
    cwd: PathBuf,
}

impl SystemRunner {
    pub fn new(home: PathBuf) -> Self {
        Self::with_env(login_env(), home)
    }

    pub fn with_env(env: Vec<(OsString, OsString)>, cwd: PathBuf) -> Self {
        Self { env, cwd }
    }

    fn path_var(&self) -> Option<OsString> {
        self.env.iter().rev().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).or_else(|| std::env::var_os("PATH"))
    }
}

impl Runner for SystemRunner {
    fn which(&self, name: &str) -> Option<PathBuf> {
        which_in(name, &self.path_var()?)
    }

    fn run_env(&self, program: &Path, args: &[OsString], timeout: Duration, env: Option<&[(OsString, OsString)]>) -> Result<Output, String> {
        let mut c = std::process::Command::new(program);
        c.args(args).current_dir(&self.cwd);
        match env {
            Some(e) => c.env_clear().envs(e.iter().map(|(k, v)| (k, v))),
            None => c.envs(self.env.iter().map(|(k, v)| (k, v))),
        };
        let name = program.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match run_bounded(c, timeout) {
            Ok(r) => Ok(Output {
                code: r.code,
                stdout: String::from_utf8_lossy(&r.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&r.stderr).into_owned(),
            }),
            Err(Bounded::Spawn(e)) => Err(format!("Gagal menjalankan {name}: {e}")),
            Err(Bounded::Timeout) => Err(format!("{name} tidak menjawab dalam {} detik", timeout.as_secs().max(1))),
        }
    }
}

pub struct Captured {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub enum Bounded {
    Spawn(std::io::Error),
    Timeout,
}

/// After the child exits, helpers it left behind get this long to let go of the pipes.
const DRAIN_GRACE: Duration = Duration::from_millis(300);

/// Runs `c` with null stdin and piped output, returning within `timeout` (plus a short drain).
/// Unix: the child gets its own session (no controlling terminal, so a background job in an
/// rc file cannot stop it with SIGTTIN), and the whole group is killed once the child exits or
/// times out, so a leftover job holding stdout cannot block the read. Output is collected
/// through a channel with a deadline; reader threads are never joined.
pub fn run_bounded(c: std::process::Command, timeout: Duration) -> Result<Captured, Bounded> {
    run_bounded_with_input(c, None, timeout)
}

/// `run_bounded` that writes `input` to the child's stdin (closed afterwards) instead of null.
pub fn run_bounded_with_input(
    mut c: std::process::Command,
    input: Option<Vec<u8>>,
    timeout: Duration,
) -> Result<Captured, Bounded> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe and touches no memory of the parent.
        unsafe {
            c.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = c.spawn().map_err(Bounded::Spawn)?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        // A thread, so a child that stops reading cannot block us past the deadline.
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let (tx, rx) = mpsc::channel::<(u8, Vec<u8>)>();
    let pipes: [(u8, Option<Box<dyn Read + Send>>); 2] = [
        (0, child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>)),
        (1, child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>)),
    ];
    for (i, p) in pipes {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = p {
                let _ = p.read_to_end(&mut buf);
            }
            let _ = tx.send((i, buf));
        });
    }
    drop(tx);
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => break None,
        }
    };
    kill_group(&mut child);
    let Some(status) = status else { return Err(Bounded::Timeout) };
    let drain_until = Instant::now() + DRAIN_GRACE;
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        match rx.recv_timeout(drain_until.saturating_duration_since(Instant::now())) {
            Ok((0, b)) => stdout = b,
            Ok((_, b)) => stderr = b,
            Err(_) => break,
        }
    }
    Ok(Captured { code: status.code(), stdout, stderr })
}

/// Kills the child's whole process group (Unix; the child leads its own session), then the
/// child itself, and reaps it.
fn kill_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    // SAFETY: plain syscall; a negative pid addresses the group the child leads.
    unsafe {
        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn which_in(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    #[cfg(windows)]
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_lowercase())
        .collect();
    for dir in std::env::split_paths(path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        #[cfg(windows)]
        for e in &exts {
            let p = dir.join(format!("{name}{e}"));
            if p.is_file() {
                return Some(p);
            }
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join(name);
            if std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
                return Some(p);
            }
        }
    }
    None
}

static LOGIN_ENV: Mutex<Option<Vec<(OsString, OsString)>>> = Mutex::new(None);
const ENV_MARK: &[u8] = b"__HERDR_SHELL_ENV__\0";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(3);

/// The login shell's environment. A successful read is kept; a failed or timed-out one is
/// not, so the next detection tries again. Empty when it cannot be read.
pub(crate) fn login_env() -> Vec<(OsString, OsString)> {
    let mut cache = LOGIN_ENV.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(env) = cache.as_ref() {
        return env.clone();
    }
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let env = read_login_env(&shell, LOGIN_TIMEOUT);
    if !env.is_empty() {
        *cache = Some(env.clone());
    }
    env
}

#[cfg(unix)]
pub fn read_login_env(shell: &std::ffi::OsStr, timeout: Duration) -> Vec<(OsString, OsString)> {
    let mut c = std::process::Command::new(shell);
    c.args(["-lic", "printf '__HERDR_SHELL_ENV__\\000'; env -0 || env"]);
    match run_bounded(c, timeout) {
        Ok(r) => parse_login_env(&r.stdout),
        Err(_) => Vec::new(),
    }
}

#[cfg(not(unix))]
pub fn read_login_env(_shell: &std::ffi::OsStr, _timeout: Duration) -> Vec<(OsString, OsString)> {
    Vec::new()
}

/// Parses `env -0` output after the marker (rc files may print before it). Without any NUL
/// after the marker (an `env` lacking -0, as on BSD) the entries are newline separated.
pub fn parse_login_env(out: &[u8]) -> Vec<(OsString, OsString)> {
    let Some(i) = out.windows(ENV_MARK.len()).position(|w| w == ENV_MARK) else { return Vec::new() };
    let body = &out[i + ENV_MARK.len()..];
    let sep = if body.contains(&0) { 0 } else { b'\n' };
    body.split(|b| *b == sep)
        .filter_map(|item| {
            let eq = item.iter().position(|b| *b == b'=')?;
            if eq == 0 {
                return None;
            }
            let k = String::from_utf8_lossy(&item[..eq]).into_owned();
            let v = String::from_utf8_lossy(&item[eq + 1..]).into_owned();
            Some((k.into(), v.into()))
        })
        .collect()
}

#[cfg(test)]
#[path = "agents_tests.rs"]
mod tests;
