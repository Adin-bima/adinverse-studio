use super::*;
use std::sync::Mutex;

/// Fake CLIs: `bins` found on PATH, `replies` keyed by "<bin> <args>".
#[derive(Default)]
struct Fake {
    bins: Vec<&'static str>,
    replies: Vec<(String, Result<Output, String>)>,
    calls: Mutex<Vec<String>>,
    timeouts: Mutex<Vec<Duration>>,
    envs: Mutex<Vec<Option<Vec<(OsString, OsString)>>>>,
}

impl Fake {
    fn with_bins(bins: &[&'static str]) -> Self {
        Self { bins: bins.to_vec(), ..Default::default() }
    }
    fn reply(mut self, call: &str, code: i32, stdout: &str, stderr: &str) -> Self {
        self.replies.push((call.into(), Ok(Output { code: Some(code), stdout: stdout.into(), stderr: stderr.into() })));
        self
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Runner for Fake {
    fn which(&self, name: &str) -> Option<PathBuf> {
        self.bins.contains(&name).then(|| PathBuf::from(format!("/bin/{name}")))
    }
    fn run_env(&self, program: &Path, args: &[OsString], t: Duration, env: Option<&[(OsString, OsString)]>) -> Result<Output, String> {
        self.envs.lock().unwrap().push(env.map(|e| e.to_vec()));
        let mut call = program.file_name().unwrap().to_string_lossy().into_owned();
        for a in args {
            call.push(' ');
            call.push_str(&a.to_string_lossy());
        }
        self.calls.lock().unwrap().push(call.clone());
        self.timeouts.lock().unwrap().push(t);
        self.replies
            .iter()
            .find(|(c, _)| *c == call)
            .map(|(_, r)| r.clone())
            .unwrap_or_else(|| Ok(Output { code: Some(1), stdout: String::new(), stderr: "unexpected".into() }))
    }
}

const CMD: &str = "/opt/herdr/adinverse-studio-cli";

fn ctx<'a>(home: &Path, r: &'a Fake) -> Ctx<'a> {
    Ctx::new(home.to_path_buf(), r, PathBuf::from(CMD), Instant::now() + DETECT_BUDGET)
}

fn state(home: &Path, r: &Fake, id: &str) -> AgentState {
    detect_one(agent(id).unwrap(), &ctx(home, r))
}

const CLAUDE_GET: &str = "adinverse-studio:\n  Scope: User config (available in all your projects)\n  Status: ✓ Connected\n  Type: stdio\n  Command: /usr/bin/adinverse-studio-cli\n  Args: mcp\n  Environment:\n\nTo remove this server, run: claude mcp remove \"adinverse-studio\" -s user\n";
const CLAUDE_NONE: &str = "No MCP server named \"adinverse-studio\". Configured servers: a, b";
const CODEX_GET: &str = r#"{
  "name": "adinverse-studio",
  "enabled": true,
  "transport": { "type": "stdio", "command": "/usr/bin/adinverse-studio-cli", "args": ["mcp"], "env": null, "cwd": null }
}"#;
const CODEX_NONE: &str = "Error: No MCP server named 'adinverse-studio' found.";

#[test]
fn table_is_data_driven_and_ids_unique() {
    let mut ids: Vec<_> = AGENTS.iter().map(|a| a.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), AGENTS.len());
    for id in ["claude", "codex", "gemini", "opencode", "cursor", "copilot", "amp", "droid"] {
        assert!(agent(id).is_some(), "{id}");
    }
    // Every file agent names a home-relative path.
    for a in AGENTS.iter().filter_map(|a| a.file.as_ref()) {
        assert!(!a.rels.is_empty() && a.rels.iter().all(|r| !r.starts_with('/')));
    }
}

#[test]
fn claude_get_parsing() {
    let ok = Output { code: Some(0), stdout: CLAUDE_GET.into(), stderr: String::new() };
    assert_eq!(parse_claude_get(&ok), Probe::Installed(Some("/usr/bin/adinverse-studio-cli mcp".into())));
    let none = Output { code: Some(1), stdout: String::new(), stderr: CLAUDE_NONE.into() };
    assert_eq!(parse_claude_get(&none), Probe::Absent);
    let bad = Output { code: Some(2), stdout: String::new(), stderr: "\nboom\n".into() };
    assert_eq!(parse_claude_get(&bad), Probe::Failed("boom".into()));
}

#[test]
fn codex_get_parsing() {
    // A warning line before the JSON is skipped.
    let ok = Output { code: Some(0), stdout: format!("WARNING: x\n{CODEX_GET}"), stderr: String::new() };
    assert_eq!(parse_codex_get(&ok), Probe::Installed(Some("/usr/bin/adinverse-studio-cli mcp".into())));
    let none = Output { code: Some(1), stdout: String::new(), stderr: CODEX_NONE.into() };
    assert_eq!(parse_codex_get(&none), Probe::Absent);
}

#[test]
fn cli_detection_statuses() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["claude"]).reply("claude mcp get adinverse-studio", 0, CLAUDE_GET, "");
    let s = state(home.path(), &r, "claude");
    assert_eq!((s.status, s.via), (Status::Installed, Via::Cli));
    assert_eq!(s.detail, "/usr/bin/adinverse-studio-cli mcp");

    let r = Fake::with_bins(&["claude"]).reply("claude mcp get adinverse-studio", 1, "", CLAUDE_NONE);
    let s = state(home.path(), &r, "claude");
    assert_eq!(s.status, Status::Missing);
    assert!(s.error.is_none());

    // Probe timeout: unknown, offered as not installed with the reason.
    let mut r = Fake::with_bins(&["claude"]);
    r.replies.push(("claude mcp get adinverse-studio".into(), Err("claude tidak menjawab dalam 2 detik".into())));
    let s = state(home.path(), &r, "claude");
    assert_eq!(s.status, Status::Missing);
    assert!(s.error.unwrap().contains("tidak menjawab"));

    // No CLI and no config folder.
    let s = state(home.path(), &Fake::default(), "claude");
    assert_eq!(s.status, Status::NotFound);
    // No CLI but a config folder: manual.
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let s = state(home.path(), &Fake::default(), "claude");
    assert_eq!(s.status, Status::Manual);
    assert_eq!(s.snippet, format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp"));
}

#[test]
fn codex_falls_back_to_its_config_file_without_cli() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["codex"]).reply("codex mcp get adinverse-studio --json", 0, CODEX_GET, "");
    assert_eq!(state(home.path(), &r, "codex").status, Status::Installed);

    std::fs::create_dir(home.path().join(".codex")).unwrap();
    std::fs::write(home.path().join(".codex/config.toml"), "[mcp_servers.adinverse-studio]\ncommand = \"x\"\n").unwrap();
    let s = state(home.path(), &Fake::default(), "codex");
    assert_eq!((s.status, s.via), (Status::Installed, Via::File));
}

#[test]
fn file_detection_and_unreadable_config() {
    let home = tempfile::tempdir().unwrap();
    // Neither binary nor folder.
    assert_eq!(state(home.path(), &Fake::default(), "cursor").status, Status::NotFound);
    // Binary on PATH, file missing: not installed yet.
    let r = Fake::with_bins(&["cursor-agent"]);
    let s = state(home.path(), &r, "cursor");
    assert_eq!((s.status, s.via), (Status::Missing, Via::File));
    assert!(s.detail.ends_with("mcp.json"));

    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let f = home.path().join(".cursor/mcp.json");
    std::fs::write(&f, r#"{"mcpServers":{"other":{"command":"o"},"adinverse-studio":{"command":"x","args":["mcp"]}}}"#).unwrap();
    assert_eq!(state(home.path(), &Fake::default(), "cursor").status, Status::Installed);

    std::fs::write(&f, "{ not json").unwrap();
    let s = state(home.path(), &Fake::default(), "cursor");
    assert_eq!(s.status, Status::Missing);
    assert_eq!(s.error.as_deref(), Some(UNREADABLE));
}

#[test]
fn opencode_uses_jsonc_when_only_that_exists() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".config/opencode");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("opencode.jsonc"), r#"{"mcp":{"adinverse-studio":{"type":"local","command":["x","mcp"]}}}"#).unwrap();
    let s = state(home.path(), &Fake::default(), "opencode");
    assert_eq!(s.status, Status::Installed);
    assert!(s.detail.ends_with("opencode.jsonc"));
}

#[test]
fn manual_agents_offer_generic_snippet() {
    let home = tempfile::tempdir().unwrap();
    let s = state(home.path(), &Fake::default(), "amp");
    assert_eq!((s.status, s.via), (Status::Manual, Via::None));
    let v: Value = serde_json::from_str(&s.snippet).unwrap();
    assert_eq!(v["mcpServers"]["adinverse-studio"], json!({ "command": CMD, "args": ["mcp"] }));
    let e = apply_one(agent("amp").unwrap(), &ctx(home.path(), &Fake::default()), true).unwrap_err();
    assert!(e.contains("manual"));
}

#[test]
fn snippets_per_format() {
    let cmd = Path::new(CMD);
    let t = snippet(agent("codex").unwrap(), cmd);
    assert!(t.contains("[mcp_servers.adinverse-studio]") && t.contains(&format!("command = \"{CMD}\"")) && t.contains("args = [\"mcp\"]"), "{t}");
    assert!(!t.contains("[mcp_servers]\n"), "{t}");
    let o: Value = serde_json::from_str(&snippet(agent("opencode").unwrap(), cmd)).unwrap();
    assert_eq!(o["mcp"]["adinverse-studio"], json!({ "type": "local", "command": [CMD, "mcp"], "enabled": true }));
}

#[test]
fn json_merge_keeps_other_servers_and_keys_in_order() {
    let text = r#"{"theme":"dark","mcpServers":{"zeta":{"url":"u","headers":{"A":"t"}},"alpha":{"command":"a"}},"after":1}"#;
    let out = edited_text(Format::McpServers, text, Path::new(CMD), true).unwrap().unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["mcpServers"]["zeta"], json!({ "url": "u", "headers": { "A": "t" } }));
    assert_eq!(v["mcpServers"]["adinverse-studio"], json!({ "command": CMD, "args": ["mcp"] }));
    let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["theme", "mcpServers", "after"]);
    let servers: Vec<_> = v["mcpServers"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(servers, ["zeta", "alpha", "adinverse-studio"]);

    // Uninstall removes only ours, order kept.
    let back = edited_text(Format::McpServers, &out, Path::new(CMD), false).unwrap().unwrap();
    let v: Value = serde_json::from_str(&back).unwrap();
    let servers: Vec<_> = v["mcpServers"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(servers, ["zeta", "alpha"]);
    // Nothing to remove: no write.
    assert_eq!(edited_text(Format::McpServers, &back, Path::new(CMD), false).unwrap(), None);
    // Empty file starts a fresh object; a non-object refuses.
    assert!(edited_text(Format::Opencode, "", Path::new(CMD), true).unwrap().unwrap().contains("\"mcp\""));
    assert_eq!(edited_text(Format::McpServers, "[1]", Path::new(CMD), true).unwrap_err(), UNREADABLE);
    assert_eq!(edited_text(Format::McpServers, r#"{"mcpServers":[]}"#, Path::new(CMD), true).unwrap_err(), UNREADABLE);
}

#[test]
fn toml_merge_keeps_comments_and_other_servers() {
    let text = "# my settings\nmodel = \"o3\" # inline\n\n[mcp_servers.other]\ncommand = \"o\"\nargs = [\"-x\"]\n\n[profiles.fast]\nmodel = \"mini\"\n";
    let out = edited_text(Format::CodexToml, text, Path::new(CMD), true).unwrap().unwrap();
    assert!(out.starts_with("# my settings\nmodel = \"o3\" # inline\n"), "{out}");
    assert!(out.contains("[mcp_servers.other]\ncommand = \"o\"\nargs = [\"-x\"]"), "{out}");
    assert!(out.contains("[profiles.fast]"), "{out}");
    assert!(out.contains(&format!("[mcp_servers.adinverse-studio]\ncommand = \"{CMD}\"\nargs = [\"mcp\"]")), "{out}");
    assert!(has_entry(Format::CodexToml, &out).unwrap());

    let back = edited_text(Format::CodexToml, &out, Path::new(CMD), false).unwrap().unwrap();
    assert!(!back.contains("adinverse-studio"), "{back}");
    assert!(back.contains("# my settings") && back.contains("[mcp_servers.other]"), "{back}");
    // Reinstall replaces our entry instead of adding a second.
    let twice = edited_text(Format::CodexToml, &out, Path::new("/new/cli"), true).unwrap().unwrap();
    assert_eq!(twice.matches("[mcp_servers.adinverse-studio]").count(), 1);
    assert!(twice.contains("command = \"/new/cli\""));

    assert_eq!(edited_text(Format::CodexToml, "a = = b", Path::new(CMD), true).unwrap_err(), UNREADABLE);
}

#[test]
fn apply_file_writes_atomically_with_one_backup_per_run() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".gemini")).unwrap();
    let f = home.path().join(".gemini/settings.json");
    let original = r#"{"mcpServers":{"other":{"command":"o"}}}"#;
    std::fs::write(&f, original).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let r = Fake::default();
    let c = ctx(home.path(), &r);
    let g = agent("gemini").unwrap();
    apply_one(g, &c, true).unwrap();
    apply_one(g, &c, false).unwrap();
    apply_one(g, &c, true).unwrap();
    // The backup holds the file as it was before this run, taken once.
    assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), original);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert!(v["mcpServers"]["other"].is_object() && v["mcpServers"]["adinverse-studio"].is_object());
    assert!(!home.path().join(".gemini/settings.json.adinverse-studio.tmp").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // A later run keeps the original backup.
    let c2 = ctx(home.path(), &r);
    apply_one(g, &c2, false).unwrap();
    assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), original);
}

#[cfg(unix)]
#[test]
fn backup_never_follows_a_symlink() {
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".gemini")).unwrap();
    let f = home.path().join(".gemini/settings.json");
    let original = r#"{"mcpServers":{}}"#;
    std::fs::write(&f, original).unwrap();
    let target = outside.path().join("victim");
    std::fs::write(&target, "keep").unwrap();
    std::os::unix::fs::symlink(&target, backup_path(&f)).unwrap();
    let r = Fake::default();
    apply_one(agent("gemini").unwrap(), &ctx(home.path(), &r), true).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    let m = std::fs::symlink_metadata(backup_path(&f)).unwrap();
    assert!(m.is_file());
    assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), original);
}

#[test]
fn apply_creates_missing_file_without_backup_and_refuses_unparsable() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let r = Fake::default();
    let cur = agent("cursor").unwrap();
    apply_one(cur, &ctx(home.path(), &r), true).unwrap();
    let f = home.path().join(".cursor/mcp.json");
    assert!(std::fs::read_to_string(&f).unwrap().contains("adinverse-studio"));
    assert!(!backup_path(&f).exists());

    std::fs::write(&f, "{ broken").unwrap();
    assert_eq!(apply_one(cur, &ctx(home.path(), &r), true).unwrap_err(), UNREADABLE);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ broken");
    assert!(!backup_path(&f).exists());
}

#[cfg(unix)]
#[test]
fn symlink_out_of_home_is_refused_inside_home_followed() {
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let target = outside.path().join("mcp.json");
    std::fs::write(&target, "{}").unwrap();
    let link = home.path().join(".cursor/mcp.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let r = Fake::default();
    let e = apply_one(agent("cursor").unwrap(), &ctx(home.path(), &r), true).unwrap_err();
    assert!(e.contains("luar folder home"), "{e}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "{}");

    // A link to a file inside home is edited in place; the link stays a link.
    std::fs::remove_file(&link).unwrap();
    let real = home.path().join("dotfiles-mcp.json");
    std::fs::write(&real, "{}").unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    apply_one(agent("cursor").unwrap(), &ctx(home.path(), &r), true).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert!(std::fs::read_to_string(&real).unwrap().contains("adinverse-studio"));
}

#[test]
fn cli_install_removes_first_then_adds_with_argv() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["claude"])
        .reply("claude mcp remove --scope user adinverse-studio", 1, "", "No MCP server found")
        .reply(&format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp"), 0, "Added", "");
    apply_one(agent("claude").unwrap(), &ctx(home.path(), &r), true).unwrap();
    assert_eq!(
        r.calls(),
        ["claude mcp remove --scope user adinverse-studio".to_string(), format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp")]
    );

    let r = Fake::with_bins(&["codex"]).reply("codex mcp remove adinverse-studio", 2, "", "permission denied");
    let e = apply_one(agent("codex").unwrap(), &ctx(home.path(), &r), true).unwrap_err();
    assert_eq!(e, "unexpected"); // the add call failed (no scripted reply)
}

#[test]
fn cli_uninstall_accepts_already_gone() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["codex"])
        .reply("codex mcp remove adinverse-studio", 1, "", "Error: nothing")
        .reply("codex mcp get adinverse-studio --json", 1, "", CODEX_NONE);
    apply_one(agent("codex").unwrap(), &ctx(home.path(), &r), false).unwrap();

    let r = Fake::with_bins(&["codex"])
        .reply("codex mcp remove adinverse-studio", 1, "", "Error: locked")
        .reply("codex mcp get adinverse-studio --json", 0, CODEX_GET, "");
    assert_eq!(apply_one(agent("codex").unwrap(), &ctx(home.path(), &r), false).unwrap_err(), "Error: locked");
}

#[test]
fn apply_all_reports_every_change() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".gemini")).unwrap();
    let r = Fake::default();
    let res = apply_all(
        &ctx(home.path(), &r),
        &[Change { id: "gemini".into(), install: true }, Change { id: "nope".into(), install: true }],
    );
    assert_eq!(res[0], ChangeResult { id: "gemini".into(), ok: true, message: "Berhasil".into(), transient: false });
    assert!(!res[1].ok);
}

#[test]
fn detect_all_lists_every_agent_in_table_order() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::default();
    let all = detect_all(&ctx(home.path(), &r));
    assert_eq!(all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), AGENTS.iter().map(|a| a.id).collect::<Vec<_>>());
    let v = serde_json::to_value(&all[0]).unwrap();
    assert_eq!(v["status"], "notFound");
    assert_eq!(v["via"], "none");
}

#[test]
fn login_env_parsing_skips_rc_noise() {
    let out = b"welcome!\n__HERDR_SHELL_ENV__\0PATH=/a:/b\0EMPTY=\0=bad\0X=1=2\0";
    let env = parse_login_env(out);
    assert_eq!(
        env,
        vec![("PATH".into(), "/a:/b".into()), ("EMPTY".into(), "".into()), ("X".into(), "1=2".into())]
    );
    assert!(parse_login_env(b"PATH=/x\0").is_empty());
}

#[test]
fn login_env_parsing_falls_back_to_newlines() {
    let out = b"motd\n__HERDR_SHELL_ENV__\0PATH=/a:/b\nHOME=/h\n\nX=1=2\n";
    assert_eq!(
        parse_login_env(out),
        vec![("PATH".into(), "/a:/b".into()), ("HOME".into(), "/h".into()), ("X".into(), "1=2".into())]
    );
}

#[cfg(unix)]
#[test]
fn login_env_reads_through_an_env_without_dash_zero() {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    // An `env` that rejects -0 like BSD env, otherwise prints one entry.
    script(&bin, "env", "[ \"$1\" = -0 ] && { echo 'env: illegal option -- 0' >&2; exit 1; }\necho PATH=/bsd");
    let sh = script(d.path(), "fakesh", &format!("PATH={}\neval \"$2\"", bin.display()));
    let env = read_login_env(sh.as_os_str(), Duration::from_secs(3));
    assert_eq!(env, vec![("PATH".into(), "/bsd".into())]);
}

#[cfg(unix)]
#[test]
fn which_needs_exec_bit() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("tool");
    std::fs::write(&f, "#!/bin/sh\n").unwrap();
    assert_eq!(which_in("tool", d.path().as_os_str()), None);
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(which_in("tool", d.path().as_os_str()), Some(f));
}

#[cfg(unix)]
#[test]
fn atomic_write_tmp_is_private_and_never_follows_a_stale_link() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let f = home.path().join(".cursor/mcp.json");
    let r = Fake::default();
    let cur = agent("cursor").unwrap();

    // New file: the tmp was created 0600 and keeps that mode after the rename.
    apply_one(cur, &ctx(home.path(), &r), true).unwrap();
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);

    // A leftover tmp symlink to a file elsewhere is removed, not written through.
    let victim = outside.path().join("victim");
    std::fs::write(&victim, "keep").unwrap();
    std::os::unix::fs::symlink(&victim, tmp_path(&f)).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o640)).unwrap();
    apply_one(cur, &ctx(home.path(), &r), false).unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    assert!(!std::fs::read_to_string(&f).unwrap().contains("adinverse-studio"));
    // The original's permissions are kept.
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o640);
    assert!(std::fs::symlink_metadata(tmp_path(&f)).is_err());
}

#[test]
fn inline_toml_servers_table_gives_clear_message() {
    let text = "mcp_servers = { other = { command = \"o\" } }\n";
    assert_eq!(edited_text(Format::CodexToml, text, Path::new(CMD), true).unwrap_err(), INLINE_TOML);
}

#[test]
fn claude_uninstall_falls_back_to_reported_scope() {
    let home = tempfile::tempdir().unwrap();
    let local = CLAUDE_GET.replace("User config (available in all your projects)", "Local config (private to you in this project)");
    let r = Fake::with_bins(&["claude"])
        .reply("claude mcp remove --scope user adinverse-studio", 1, "", "No user-scoped MCP server found")
        .reply("claude mcp get adinverse-studio", 0, &local, "")
        .reply("claude mcp remove --scope local adinverse-studio", 0, "Removed", "");
    apply_one(agent("claude").unwrap(), &ctx(home.path(), &r), false).unwrap();
    assert_eq!(r.calls().last().unwrap(), "claude mcp remove --scope local adinverse-studio");
    assert_eq!(claude_scope(&Output { code: Some(0), stdout: CLAUDE_GET.into(), stderr: String::new() }), Some("user"));
}

#[test]
fn blocked_command_still_allows_removal() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    std::fs::write(home.path().join(".cursor/mcp.json"), r#"{"mcpServers":{"adinverse-studio":{"command":"x"}}}"#).unwrap();
    std::fs::create_dir(home.path().join(".gemini")).unwrap();
    let r = Fake::default();
    let res = apply_all_or_block(
        &ctx(home.path(), &r),
        &[Change { id: "cursor".into(), install: false }, Change { id: "gemini".into(), install: true }],
        Some("adinverse-studio-cli.exe tidak ditemukan".into()),
    );
    assert!(res[0].ok, "{:?}", res[0]);
    assert_eq!((res[1].ok, res[1].message.as_str()), (false, "adinverse-studio-cli.exe tidak ditemukan"));
    assert!(!home.path().join(".gemini/settings.json").exists());
}

#[test]
fn snippet_quoting_per_os() {
    let p = Path::new("C:\\Program Files\\Adinverse Studio\\adinverse-studio-cli.exe");
    assert_eq!(quote_path(p, true), "\"C:\\Program Files\\Adinverse Studio\\adinverse-studio-cli.exe\"");
    assert_eq!(quote_path(Path::new("/opt/my app/cli"), false), "'/opt/my app/cli'");
}

#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(unix)]
#[test]
fn login_env_returns_when_a_background_job_holds_stdout() {
    let d = tempfile::tempdir().unwrap();
    let sh = script(d.path(), "fakesh", "sleep 30 &\nprintf '__HERDR_SHELL_ENV__\\000PATH=/x\\000'");
    let t = Instant::now();
    let env = read_login_env(sh.as_os_str(), Duration::from_secs(3));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert_eq!(env, vec![("PATH".into(), "/x".into())]);
}

#[cfg(unix)]
#[test]
fn runner_bounds_lingering_jobs_and_timeouts() {
    let d = tempfile::tempdir().unwrap();
    let r = SystemRunner::with_env(Vec::new(), d.path().to_path_buf());
    let held = script(d.path(), "held", "sleep 30 &\necho done\necho warn >&2\nexit 3");
    let t = Instant::now();
    let o = r.run(&held, &[], Duration::from_secs(2)).unwrap();
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert_eq!((o.code, o.stdout.trim(), o.stderr.trim()), (Some(3), "done", "warn"));

    let slow = script(d.path(), "slow", "sleep 30");
    let t = Instant::now();
    let e = r.run(&slow, &[], Duration::from_millis(300)).unwrap_err();
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(e.contains("tidak menjawab"), "{e}");
}

// ---- legacy migration ----

fn legacy_ctx<'a>(home: &Path, r: &'a Fake) -> Ctx<'a> {
    ctx(home, r).for_server(LEGACY_SERVER)
}

fn migrate(home: &Path, r: &Fake) -> Vec<ChangeResult> {
    migrate_legacy(&ctx(home, r), &legacy_ctx(home, r))
}

const CLAUDE_LEGACY: &str = "herdr-shell:\n  Scope: User config (available in all your projects)\n  Type: stdio\n  Command: /old/herdr-shell-cli\n  Args: mcp\n";
const CLAUDE_LEGACY_NONE: &str = "No MCP server named \"herdr-shell\". Configured servers: a";

fn claude_legacy_replies() -> Fake {
    Fake::with_bins(&["claude"])
        .reply("claude mcp get herdr-shell", 0, CLAUDE_LEGACY, "")
        .reply("claude mcp add --scope user adinverse-studio -- /opt/herdr/adinverse-studio-cli mcp", 0, "", "")
        .reply("claude mcp remove --scope user herdr-shell", 0, "", "")
}

fn mutating(r: &Fake) -> Vec<String> {
    r.calls().into_iter().filter(|c| c.contains(" add ") || c.contains(" remove ")).collect()
}

#[test]
fn migrates_claude_entry() {
    let home = tempfile::tempdir().unwrap();
    let r = claude_legacy_replies();
    let res = migrate(home.path(), &r);
    assert_eq!(res, vec![ChangeResult { id: "claude".into(), ok: true, message: "Berhasil".into(), transient: false }]);
    let calls = mutating(&r);
    let add = calls.iter().position(|c| c == &format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp")).unwrap();
    let rm = calls.iter().position(|c| c == "claude mcp remove --scope user herdr-shell").unwrap();
    assert!(add < rm, "{calls:?}");
}

#[test]
fn migrates_cursor_file() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let f = home.path().join(".cursor/mcp.json");
    let before = r#"{"mcpServers":{"herdr-shell":{"command":"/old","args":["mcp"]},"other":{"command":"x"}}}"#;
    std::fs::write(&f, before).unwrap();
    let res = migrate(home.path(), &Fake::default());
    assert_eq!(res.len(), 1);
    assert_eq!((res[0].id.as_str(), res[0].ok), ("cursor", true));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let servers = v["mcpServers"].as_object().unwrap();
    assert!(servers.contains_key("adinverse-studio") && servers.contains_key("other"));
    assert!(!servers.contains_key("herdr-shell"));
    assert_eq!(servers["adinverse-studio"]["command"], CMD);
    // The backup holds the file as it was before the first change, written once.
    assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), before);
}

#[test]
fn keeps_old_when_new_fails() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["claude"])
        .reply("claude mcp get herdr-shell", 0, CLAUDE_LEGACY, "")
        .reply("claude mcp add --scope user adinverse-studio -- /opt/herdr/adinverse-studio-cli mcp", 1, "", "add boom");
    let res = migrate(home.path(), &r);
    assert_eq!(res, vec![ChangeResult { id: "claude".into(), ok: false, message: "add boom".into(), transient: false }]);
    assert!(!r.calls().iter().any(|c| c.contains("remove --scope user herdr-shell")), "{:?}", r.calls());
}

#[test]
fn skips_agent_without_legacy() {
    let home = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["claude"]).reply("claude mcp get herdr-shell", 1, "", CLAUDE_LEGACY_NONE);
    assert!(migrate(home.path(), &r).is_empty());
    assert!(mutating(&r).is_empty(), "{:?}", mutating(&r));
}

#[test]
fn unreadable_config_reported() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".gemini")).unwrap();
    std::fs::write(home.path().join(".gemini/settings.json"), "{ not json").unwrap();
    let r = claude_legacy_replies();
    let res = migrate(home.path(), &r);
    let gemini = res.iter().find(|c| c.id == "gemini").unwrap();
    assert_eq!((gemini.ok, gemini.message.as_str()), (false, UNREADABLE));
    assert!(res.iter().any(|c| c.id == "claude" && c.ok));
}

#[test]
fn skips_agent_with_missing_cli() {
    let home = tempfile::tempdir().unwrap();
    // No `claude` or `codex` on PATH and no config folders: nothing to move, nothing failed.
    let r = Fake::default();
    assert!(migrate(home.path(), &r).is_empty());
    assert!(r.calls().is_empty());
}

#[test]
fn transient_probe_error_is_flagged() {
    let home = tempfile::tempdir().unwrap();
    let mut r = Fake::with_bins(&["claude"]);
    r.replies.push(("claude mcp get herdr-shell".into(), Err("claude tidak menjawab dalam 4 detik".into())));
    let res = migrate(home.path(), &r);
    assert_eq!(res.len(), 1);
    assert!(!res[0].ok && res[0].transient, "{res:?}");
    // A CLI that answers with an error is a definite failure.
    let r = Fake::with_bins(&["claude"]).reply("claude mcp get herdr-shell", 2, "", "boom");
    let res = migrate(home.path(), &r);
    assert!(!res[0].ok && !res[0].transient, "{res:?}");
}

#[test]
fn each_agent_gets_a_fresh_deadline() {
    let home = tempfile::tempdir().unwrap();
    let r = claude_legacy_replies();
    // Contexts whose shared deadline has already passed.
    let past = Instant::now();
    let new = ctx(home.path(), &r).with_deadline(past);
    let legacy = new.for_server(LEGACY_SERVER);
    let res = migrate_legacy(&new, &legacy);
    assert!(res.iter().all(|c| c.ok), "{res:?}");
    let probe_timeout = r.timeouts.lock().unwrap()[0];
    assert!(probe_timeout > Duration::from_secs(1), "{probe_timeout:?}");
}

#[test]
fn claude_env_per_dir() {
    let home = Path::new("/h");
    let base = vec![(OsString::from("A"), OsString::from("1")), (OsString::from("CLAUDE_CONFIG_DIR"), OsString::from("/old"))];
    let def = claude_env_for(&home.join(".claude"), home, &base);
    assert_eq!(def, vec![(OsString::from("A"), OsString::from("1"))]);
    let other = claude_env_for(Path::new("/x/cfg"), home, &base);
    assert!(other.contains(&(OsString::from("CLAUDE_CONFIG_DIR"), OsString::from("/x/cfg"))));
    assert_eq!(other.iter().filter(|(k, _)| k == "CLAUDE_CONFIG_DIR").count(), 1);
}

#[test]
fn layered_env_inherits_process_env_and_login_wins() {
    let get = |e: &[(OsString, OsString)], k: &str| e.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let empty = layered_env(Vec::new());
    assert_eq!(get(&empty, "PATH"), std::env::var_os("PATH"));
    #[cfg(unix)]
    assert_eq!(get(&empty, "HOME"), std::env::var_os("HOME"));
    let over = layered_env(vec![("PATH".into(), "/login/bin".into()), ("ONLY_LOGIN".into(), "1".into())]);
    assert_eq!(get(&over, "PATH"), Some(OsString::from("/login/bin")));
    assert_eq!(over.iter().filter(|(k, _)| k == "PATH").count(), 1);
    assert_eq!(get(&over, "ONLY_LOGIN"), Some(OsString::from("1")));
}

#[test]
fn apply_claude_in_dir_runs_cli_with_env() {
    let d = tempfile::tempdir().unwrap();
    let r = Fake::with_bins(&["claude"])
        .reply("claude mcp remove --scope user adinverse-studio", 0, "", "")
        .reply(&format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp"), 0, "", "")
        .reply("claude mcp get adinverse-studio", 1, "", CLAUDE_NONE);
    let c = ctx(d.path(), &r).with_env(Vec::new());
    apply_claude_in_dir(Path::new("/x/cfg"), &c, true).unwrap();
    assert!(r.calls().contains(&format!("claude mcp add --scope user adinverse-studio -- {CMD} mcp")));
    let envs = r.envs.lock().unwrap();
    assert!(!envs.is_empty());
    for e in envs.iter() {
        assert_eq!(e.as_deref(), Some(&[(OsString::from("CLAUDE_CONFIG_DIR"), OsString::from("/x/cfg"))][..]));
    }
}
