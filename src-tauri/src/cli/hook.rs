use super::heavy::holder_from_env;
use super::hook_external::{ExternalCtx, ExternalRule};
use super::hook_rules::{BrowserRule, HeavyRule, HookInput, HookRule, Verdict, evaluate, needs_browser_lease, raw_segments};
use crate::control::{self, Reply, Request};
use crate::gate::lease::LeaseKind;
use crate::datafile::read_json;
use crate::gate::GateName;
use crate::studio::{layer, settings};
use crate::team::auto::makecall::{resolve, MakeCall};
use crate::team::auto::policy::BUILTIN_EXTERNAL;
use crate::team::model::{TeamMode, TeamsFile, TEAMS_FILE};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LEASE_WAIT: Duration = Duration::from_secs(2);

/// Gate for Claude Code's `PreToolUse` hook. Exit 2 would block the tool call, so nothing
/// here may fail: every error path allows (empty stdout, exit 0). A deny is a JSON on stdout.
/// Sync on purpose: no runtime exists until the GUI must be asked about a browser lease.
pub fn run_pre_tool_use(stdin: &str, env: &HashMap<String, String>, data_dir: &Path, control: &str) -> (String, i32) {
    match decide(stdin, env, data_dir, control) {
        Some(reason) => (deny_json(&reason), 0),
        None => (String::new(), 0),
    }
}

fn deny_json(reason: &str) -> String {
    serde_json::json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": reason,
    }})
    .to_string()
}

const BAD_INPUT: &str = "Input hook tidak terbaca; perintah ditolak di mode full auto";
const NO_GUI: &str = "Adinverse Studio belum berjalan; Makefile tim butuh approval dari aplikasi";

/// Unreadable input: only a full-auto member pane (or any pane while `teams.json` is corrupt)
/// is denied; every other pane keeps the 3a-2 fail-open behaviour.
fn bad_input(env: &HashMap<String, String>, data_dir: &Path) -> Option<String> {
    let session = env.get("HERDR_SESSION").map(String::as_str).unwrap_or("");
    let pane = env.get("HERDR_PANE_ID").map(String::as_str).unwrap_or("");
    match read_json::<TeamsFile>(&data_dir.join(TEAMS_FILE)) {
        Err(_) => Some(BAD_INPUT.into()),
        Ok(f) => f.member(session, pane).filter(|(t, _)| t.mode == TeamMode::FullAuto).map(|_| BAD_INPUT.into()),
    }
}

fn dedup_push(out: &mut Vec<String>, items: impl IntoIterator<Item = String>) {
    for i in items {
        if !out.contains(&i) {
            out.push(i);
        }
    }
}

/// `Some(reason)` = deny.
fn decide(stdin: &str, env: &HashMap<String, String>, data_dir: &Path, control: &str) -> Option<String> {
    let v: Option<serde_json::Value> = serde_json::from_str(stdin).ok();
    if let Some(tool) = v.as_ref().and_then(|v| v.get("tool_name")).and_then(|t| t.as_str()) {
        if tool != "Bash" {
            return None;
        }
    }
    if env.get("HERDR_PANE_ID").is_none_or(|p| p.is_empty()) {
        return None;
    }
    let parsed = v.as_ref().and_then(|v| {
        v.get("tool_name")?;
        let command = v.get("tool_input")?.get("command")?.as_str()?.to_string();
        let cwd = v.get("cwd").and_then(|c| c.as_str()).or_else(|| env.get("PWD").map(String::as_str))?.to_string();
        Some((command, cwd))
    });
    let Some((command, cwd)) = parsed else { return bad_input(env, data_dir) };
    let cwd = Path::new(&cwd);
    let session = env.get("HERDR_SESSION").map(String::as_str).unwrap_or("");
    let pane = env.get("HERDR_PANE_ID").map(String::as_str).unwrap_or("");

    let (team_member, full_auto, policy) = match read_json::<TeamsFile>(&data_dir.join(TEAMS_FILE)) {
        Err(_) => (true, true, None),
        Ok(f) => match f.member(session, pane) {
            Some((t, _)) => (
                true,
                t.mode == TeamMode::FullAuto,
                t.auto.as_ref().map(|a| a.policy.clone()).filter(|p| !p.makefile.is_empty()),
            ),
            None => (false, false, None),
        },
    };
    let team = settings::load(data_dir, None);
    let project = layer::load_layer(cwd, &team);
    if project.is_none() && !full_auto && policy.is_none() {
        return None;
    }

    let mut patterns: Vec<String> = Vec::new();
    dedup_push(&mut patterns, BUILTIN_EXTERNAL.iter().map(|s| s.to_string()));
    if let Some(l) = &project {
        dedup_push(&mut patterns, l.front.auto.external_patterns.iter().cloned());
    }
    let (makefile, targets) = match &policy {
        Some(p) => {
            dedup_push(&mut patterns, p.patterns.iter().cloned());
            (Some(PathBuf::from(&p.makefile)), p.targets.clone())
        }
        None => (
            project.as_ref().and_then(|l| l.makefile_path()),
            project.as_ref().map(|l| l.external_targets()).unwrap_or_default(),
        ),
    };
    let ext = ExternalRule {
        ctx: ExternalCtx {
            patterns,
            full_auto,
            team_member,
            makefile: makefile.map(|m| resolve(&m, cwd)),
            targets,
            cwd: cwd.to_path_buf(),
            single_segment: raw_segments(&command).len() == 1,
        },
    };
    if let Some(Verdict::Deny(reason)) = ext.anywhere(&command) {
        return Some(reason);
    }

    let browser = BrowserRule::with_builtin(project.as_ref().map(|l| l.browser_patterns()).unwrap_or(&[]));
    let holds_browser_lease = if needs_browser_lease(&command, &browser.patterns) {
        holds_browser_lease(control, env)
    } else {
        None
    };
    let heavy = HeavyRule { patterns: project.as_ref().map(|l| l.heavy_patterns().to_vec()).unwrap_or_default() };
    let rules: [&dyn HookRule; 3] = [&heavy, &browser, &ext];
    if let Verdict::Deny(reason) = evaluate(&rules, &HookInput { command: command.clone(), holds_browser_lease }) {
        return Some(reason);
    }
    let call = ext.team_call(&command)?;
    consume_grant(control, env, call).err()
}

/// Spends the one-time grant for a team Makefile call; `Err(reason)` = deny.
fn consume_grant(control: &str, env: &HashMap<String, String>, call: MakeCall) -> Result<(), String> {
    let holder = holder_from_env(env).ok_or_else(|| "Pane tidak dikenali; Makefile tim butuh approval dari aplikasi".to_string())?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| NO_GUI.to_string())?;
    let reply = rt.block_on(async {
        tokio::time::timeout(LEASE_WAIT, async {
            let mut conn = control::connect(control).await?;
            let req = Request::ConsumeGrant { holder, target: call.target, args: call.args };
            control::request_timeout(&mut conn, &req, LEASE_WAIT).await.ok()
        })
        .await
        .ok()
        .flatten()
    });
    match reply {
        Some(Reply::Json(v)) if v.get("ok").and_then(|o| o.as_bool()) == Some(true) => Ok(()),
        Some(Reply::Json(v)) => Err(v.get("reason").and_then(|r| r.as_str()).unwrap_or("Approval ditolak").to_string()),
        Some(Reply::Error { message }) => Err(message),
        _ => Err(NO_GUI.to_string()),
    }
}

/// `None` = the GUI is not reachable (or answered oddly); otherwise whether this pane holds a
/// `browser` slot lease.
fn holds_browser_lease(control: &str, env: &HashMap<String, String>) -> Option<bool> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    let holder = holder_from_env(env);
    rt.block_on(async {
        tokio::time::timeout(LEASE_WAIT, async {
            let mut conn = control::connect(control).await?;
            match control::request_timeout(&mut conn, &Request::LeaseList, LEASE_WAIT).await.ok()? {
                Reply::Leases { leases, .. } => Some(leases.iter().any(|l| {
                    Some(&l.holder) == holder.as_ref()
                        && matches!(&l.kind, LeaseKind::Slot { gate, .. } if *gate == GateName::browser())
                })),
                _ => None,
            }
        })
        .await
        .ok()
        .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{self, handler::AppControl, spawn_server, Reply, Request};
    use crate::gate::lease::LeaseHolder;
    use crate::gate::GateName;
    use crate::memory::Sample;
    use std::sync::Arc;

    const STUDIO: &str = "---\nversion: 1\nheavy_commands: [\"cargo test\"]\n---\n";

    struct Fx {
        repo: tempfile::TempDir,
        data: tempfile::TempDir,
    }

    fn fx() -> Fx {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        std::fs::write(repo.path().join("STUDIO.md"), STUDIO).unwrap();
        Fx { repo, data: tempfile::tempdir().unwrap() }
    }

    fn pane_env() -> HashMap<String, String> {
        [("HERDR_SESSION", "kerja"), ("HERDR_PANE_ID", "w1:p2")].map(|(k, v)| (k.to_string(), v.to_string())).into()
    }

    fn input(tool: &str, cmd: &str, cwd: &Path) -> String {
        serde_json::json!({"tool_name": tool, "tool_input": {"command": cmd}, "cwd": cwd}).to_string()
    }

    fn run(f: &Fx, stdin: &str, env: &HashMap<String, String>) -> (String, i32) {
        run_pre_tool_use(stdin, env, f.data.path(), "tidak-ada-server")
    }

    #[test]
    fn bad_input_allows() {
        let f = fx();
        let allow = (String::new(), 0);
        assert_eq!(run(&f, "{bad", &pane_env()), allow);
        assert_eq!(run(&f, "", &pane_env()), allow);
        assert_eq!(run(&f, &input("Edit", "cargo test", f.repo.path()), &pane_env()), allow);
        assert_eq!(run(&f, &input("Bash", "cargo test", f.repo.path()), &HashMap::new()), allow);
        let bare = tempfile::tempdir().unwrap();
        assert_eq!(run(&f, &input("Bash", "cargo test", bare.path()), &pane_env()), allow);
        // Positive control: the same fixture with valid input denies.
        assert_ne!(run(&f, &input("Bash", "cargo test", f.repo.path()), &pane_env()), allow);
    }

    #[test]
    fn deny_json_shape() {
        let f = fx();
        let (out, code) = run(&f, &input("Bash", "cargo test -p x", f.repo.path()), &pane_env());
        assert_eq!(code, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(v["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("adinverse-studio-cli heavy -- cargo test -p x"));
        let wrapped = input("Bash", "adinverse-studio-cli heavy -- cargo test", f.repo.path());
        assert_eq!(run(&f, &wrapped, &pane_env()), (String::new(), 0));
    }

    #[test]
    fn browser_without_gui_denies_and_unrelated_allows() {
        let f = fx();
        let (out, code) = run(&f, &input("Bash", "playwright-cli open x", f.repo.path()), &pane_env());
        assert_eq!(code, 0);
        assert!(out.contains("belum berjalan"), "{out}");
        assert_eq!(run(&f, &input("Bash", "ls -la", f.repo.path()), &pane_env()), (String::new(), 0));
    }

    #[test]
    fn lease_checked_through_gui() {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let f = fx();
        let name = control::control_name(f.data.path(), &f.data.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let _srv = rt.block_on(async {
            let (tx, rx) = tokio::sync::watch::channel(Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() });
            std::mem::forget(tx);
            let gate = crate::gate::GateService::with_limits(
                rx,
                Arc::new(crate::reminders::scheduler::NullEmitter),
                f.data.path().to_path_buf(),
                crate::memory::Limits::default(),
            );
            let srv = spawn_server(
                name.clone(),
                Arc::new(AppControl {
                    reminders: crate::reminders::scheduler::ReminderService::headless(f.data.path()),
                    memory: None,
                    gate: Some(gate),
                    queue: None,
                    studio: None,
                    caller_lookup: None,
                    teams: None,
                }),
            );
            tokio::task::yield_now().await;
            srv
        });
        let lease_for = |pane: &str| {
            rt.block_on(async {
                let mut conn = control::connect(&name).await.unwrap();
                let holder = LeaseHolder { session: "kerja".into(), pane: pane.into() };
                let req = Request::SlotLease { gate: GateName::browser(), expect_mb: None, timeout_s: 5, holder };
                assert!(matches!(control::request(&mut conn, &req).await.unwrap(), Reply::Lease(_)));
            })
        };
        let cmd = input("Bash", "playwright-cli open x", f.repo.path());
        // GUI is up but nobody holds a lease yet.
        let (out, _) = run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name);
        assert!(out.contains("acquire_slot"), "{out}");
        lease_for("w9:p9");
        let (out, _) = run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name);
        assert!(out.contains("acquire_slot"), "lease milik pane lain: {out}");
        lease_for("w1:p2");
        assert_eq!(run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name), (String::new(), 0));
    }

    // ---- team Makefile and full auto -------------------------------------------------------

    use crate::control::{BoxFuture, ControlHandler, ReplySink};
    use crate::studio::personas::Role;
    use crate::team::auto::policy::AutoPolicy;
    use crate::team::auto::scope::{AutoRun, ScopeKind};
    use crate::team::model::{Member, MemberState, Team, TeamKind};
    use std::sync::Mutex;

    const TEAM_STUDIO: &str = "---\nversion: 1\nheavy_commands: [\"cargo test\"]\nauto:\n  makefile: ops/studio.mk\n---\n## Definisi selesai\nLolos review.\n";

    fn team_fx() -> Fx {
        let f = fx();
        std::fs::write(f.repo.path().join("STUDIO.md"), TEAM_STUDIO).unwrap();
        std::fs::create_dir_all(f.repo.path().join("ops")).unwrap();
        std::fs::write(f.repo.path().join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        f
    }

    fn write_teams(f: &Fx, mode: TeamMode, policy: Option<AutoPolicy>) {
        let member = Member {
            pane: "w1:p2".into(),
            workspace_id: "w1".into(),
            persona: "senior-be".into(),
            role: Role::Senior,
            field: None,
            parent: None,
            task_id: None,
            title: None,
            cwd: f.repo.path().to_string_lossy().into_owned(),
            branch: None,
            state: MemberState::Working,
            lease_ids: vec![],
            created_ms: 0,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        };
        let auto = policy.map(|policy| AutoRun {
            scope: ScopeKind::Plans,
            source: String::new(),
            items: vec![],
            items_set: true,
            qa_check_min: 30,
            last_qa_check_ms: 0,
            finished: false,
            policy,
        });
        let team = Team {
            name: "epic-toko".into(),
            kind: TeamKind::Epic,
            mode,
            session: "kerja".into(),
            workspace_id: "w1".into(),
            cwd: f.repo.path().to_string_lossy().into_owned(),
            repo: None,
            config_dir: None,
            results_dir: "/tmp/r".into(),
            created_ms: 0,
            next_task: 1,
            closed: false,
            members: vec![member],
            paused: false,
            auto,
            approvals: vec![],
        };
        let file = TeamsFile { version: 1, teams: vec![team], digest_day: None };
        std::fs::write(f.data.path().join(TEAMS_FILE), serde_json::to_string(&file).unwrap()).unwrap();
    }

    fn snapshot(f: &Fx, patterns: &[&str]) -> AutoPolicy {
        AutoPolicy {
            allow: vec![],
            targets: crate::studio::project::MAKE_TARGETS.iter().map(|s| s.to_string()).collect(),
            patterns: patterns.iter().map(|s| s.to_string()).collect(),
            makefile: std::fs::canonicalize(f.repo.path().join("ops/studio.mk")).unwrap().to_string_lossy().into_owned(),
            makefile_text: "push:\n\t@true\n".into(),
            taken_ms: 1,
        }
    }

    const MAKE_PUSH: &str = "make -f ops/studio.mk push BRANCH=fe-1";
    const ALLOW: (String, i32) = (String::new(), 0);

    #[test]
    fn bad_input_in_full_auto_denies() {
        let f = team_fx();
        write_teams(&f, TeamMode::FullAuto, Some(snapshot(&f, &["git push"])));
        let (out, code) = run(&f, "{bad", &pane_env());
        assert_eq!(code, 0);
        assert!(out.contains("Input hook tidak terbaca"), "{out}");
        let other: HashMap<String, String> =
            [("HERDR_SESSION", "kerja"), ("HERDR_PANE_ID", "w9:p9")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        assert_eq!(run(&f, "{bad", &other), ALLOW);
        assert_eq!(run(&f, "{bad", &HashMap::new()), ALLOW);
        std::fs::write(f.data.path().join(TEAMS_FILE), "{rusak").unwrap();
        assert!(run(&f, "{bad", &other).0.contains("Input hook tidak terbaca"));
        assert!(run(&f, "{bad", &pane_env()).0.contains("Input hook tidak terbaca"));
        // A corrupt teams.json is full auto for every pane with STUDIO.md: anywhere-text is denied.
        assert!(run(&f, &input("Bash", "rg \"git push\" docs", f.repo.path()), &pane_env()).0.contains("request_approval"));
    }

    #[test]
    fn no_gui_denies_team_make() {
        let f = team_fx();
        write_teams(&f, TeamMode::Manual, None);
        let (out, code) = run(&f, &input("Bash", MAKE_PUSH, f.repo.path()), &pane_env());
        assert_eq!(code, 0);
        assert!(out.contains("belum berjalan"), "{out}");
        assert_eq!(run(&f, &input("Bash", "git status", f.repo.path()), &pane_env()), ALLOW);
        // Not a team member: the team Makefile is refused outright.
        let other: HashMap<String, String> =
            [("HERDR_SESSION", "kerja"), ("HERDR_PANE_ID", "w9:p9")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        assert!(run(&f, &input("Bash", MAKE_PUSH, f.repo.path()), &other).0.contains("hanya untuk anggota tim"));
    }

    #[test]
    fn snapshot_patterns_survive_studio_edit() {
        let f = team_fx();
        write_teams(&f, TeamMode::FullAuto, Some(snapshot(&f, &["git push", "./scripts/rilis.sh"])));
        // STUDIO.md has no such pattern now.
        let (out, _) = run(&f, &input("Bash", "./scripts/rilis.sh v1", f.repo.path()), &pane_env());
        assert!(out.contains("request_approval"), "{out}");
        assert_eq!(run(&f, &input("Bash", "git status", f.repo.path()), &pane_env()), ALLOW);
    }

    /// Stands in for the GUI's grant book: one grant for (`push`, `BRANCH=fe-1`) from pane `w1:p2`.
    struct StubGrants {
        grants: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl ControlHandler for StubGrants {
        fn handle(&self, req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
            let reply = match req {
                Request::ConsumeGrant { holder, target, args } => {
                    let mut g = self.grants.lock().unwrap();
                    match g.iter().position(|x| holder.pane == "w1:p2" && x.0 == target && x.1 == args) {
                        Some(i) => {
                            g.remove(i);
                            Reply::Json(serde_json::json!({"ok": true}))
                        }
                        None => Reply::Json(serde_json::json!({"ok": false, "reason": format!("Tidak ada approval untuk {target} dengan argumen ini")})),
                    }
                }
                _ => Reply::Error { message: "bukan tes ini".into() },
            };
            Box::pin(async move {
                out.send(reply).await;
            })
        }
    }

    fn stub_server(f: &Fx, rt: &tokio::runtime::Runtime, grants: Vec<(String, Vec<String>)>) -> (String, tokio::task::JoinHandle<()>) {
        let name = control::control_name(f.data.path(), &f.data.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let srv = rt.block_on(async {
            let srv = spawn_server(name.clone(), Arc::new(StubGrants { grants: Mutex::new(grants) }));
            tokio::task::yield_now().await;
            srv
        });
        (name, srv)
    }

    #[test]
    fn grant_flow_through_gui() {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let f = team_fx();
        write_teams(&f, TeamMode::Manual, None);
        let (name, _srv) = stub_server(&f, &rt, vec![("push".into(), vec!["BRANCH=fe-1".into()])]);
        let cmd = input("Bash", MAKE_PUSH, f.repo.path());
        assert_eq!(run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name), ALLOW);
        let (out, _) = run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("Tidak ada approval"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_makefile_needs_grant() {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let f = team_fx();
        write_teams(&f, TeamMode::Manual, None);
        std::os::unix::fs::symlink(f.repo.path().join("ops/studio.mk"), f.repo.path().join("x.mk")).unwrap();
        let (name, _srv) = stub_server(&f, &rt, vec![]);
        let cmd = input("Bash", "make -f x.mk push", f.repo.path());
        let (out, _) = run_pre_tool_use(&cmd, &pane_env(), f.data.path(), &name);
        assert!(out.contains("Tidak ada approval"), "{out}");
        // A different Makefile is not the team's and needs nothing.
        std::fs::write(f.repo.path().join("Makefile"), "test:\n\t@true\n").unwrap();
        assert_eq!(run_pre_tool_use(&input("Bash", "make test", f.repo.path()), &pane_env(), f.data.path(), &name), ALLOW);
    }

    /// Ruling Q3: the team Makefile is compared by canonical path even when the project is
    /// reached through a symlinked directory.
    #[cfg(unix)]
    #[test]
    fn symlinked_base_dir_in_manual_team() {
        let f = team_fx();
        write_teams(&f, TeamMode::Manual, None);
        let holder = tempfile::tempdir().unwrap();
        let link = holder.path().join("via");
        std::os::unix::fs::symlink(f.repo.path(), &link).unwrap();
        let (out, _) = run(&f, &input("Bash", "make -f ops/studio.mk lint", &link), &pane_env());
        assert!(out.contains("bukan tindakan keluar"), "{out}");
    }
}
