use super::heavy::holder_from_env;
use super::hook_rules::{BrowserRule, HeavyRule, HookInput, HookRule, Verdict, evaluate, needs_browser_lease};
use crate::control::{self, Reply, Request};
use crate::gate::lease::LeaseKind;
use crate::gate::GateName;
use crate::studio::{layer, settings};
use std::collections::HashMap;
use std::path::Path;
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

/// `Some(reason)` = deny.
fn decide(stdin: &str, env: &HashMap<String, String>, data_dir: &Path, control: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(stdin).ok()?;
    if v.get("tool_name")?.as_str()? != "Bash" {
        return None;
    }
    if env.get("HERDR_PANE_ID").is_none_or(|p| p.is_empty()) {
        return None;
    }
    let command = v.get("tool_input")?.get("command")?.as_str()?.to_string();
    let cwd = v.get("cwd").and_then(|c| c.as_str()).or_else(|| env.get("PWD").map(String::as_str))?;
    let team = settings::load(data_dir, None);
    let project = layer::load_layer(Path::new(cwd), &team)?;
    let browser = BrowserRule::with_builtin(project.browser_patterns());
    let holds_browser_lease = if needs_browser_lease(&command, &browser.patterns) {
        holds_browser_lease(control, env)
    } else {
        None
    };
    let heavy = HeavyRule { patterns: project.heavy_patterns().to_vec() };
    let rules: [&dyn HookRule; 2] = [&heavy, &browser];
    match evaluate(&rules, &HookInput { command, holds_browser_lease }) {
        Verdict::Deny(reason) => Some(reason),
        Verdict::Allow => None,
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
}
