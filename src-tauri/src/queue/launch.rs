//! Starts one queued task in herdr: a new space (or worktree), the agent in its first pane,
//! then the prompt. Everything goes through the herdr socket API; no shell is involved, the
//! prompt is sent as text.

use super::model::TaskSpec;
use crate::team::launch::set_config_dir;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// herdr socket API of one session. The GUI implements it on the registry; tests use a fake.
pub trait HerdrApi: Send + Sync {
    fn call<'a>(&'a self, session: &'a str, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value, String>>;
}

/// `agent.start` returns before the agent reads input; it is polled this often until ready.
const READY_POLL: Duration = Duration::from_millis(500);
/// Budget for creating the space and starting the agent.
pub const START_BUDGET: Duration = Duration::from_secs(30);
/// Budget for the agent to get ready and take the prompt, after `agent.start` succeeded.
/// Both budgets together are the 60 s launch limit.
pub const PROMPT_BUDGET: Duration = Duration::from_secs(30);

/// Why a launch did not finish. `ids` is set once the space exists; `agent_started` once
/// `agent.start` succeeded (the agent may then be running in that pane).
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchFailure {
    pub message: String,
    pub ids: Option<(String, String)>,
    pub agent_started: bool,
}

impl LaunchFailure {
    fn before_space(message: String) -> Self {
        Self { message, ids: None, agent_started: false }
    }
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    cur.as_str().filter(|s| !s.is_empty())
}

/// Workspace and first pane from a `workspace.create` / `worktree.create` result
/// (`root_pane.pane_id`, herdr 0.8).
pub fn created_ids(v: &Value) -> Option<(String, String)> {
    let ws = str_at(v, &["workspace", "workspace_id"]).or_else(|| str_at(v, &["workspace_id"]))?;
    let pane = str_at(v, &["root_pane", "pane_id"]).or_else(|| str_at(v, &["pane_id"]))?;
    Some((ws.to_string(), pane.to_string()))
}

fn not_ready(e: &str) -> bool {
    e.starts_with("agent_not_ready")
}

/// Waits until herdr reports the agent ready for input, at most until `deadline`.
async fn wait_ready(api: &dyn HerdrApi, session: &str, pane: &str, deadline: Instant) -> Result<(), String> {
    loop {
        let r = timeout_at(deadline, api.call(session, "agent.get", json!({ "target": pane }))).await;
        match &r {
            Ok(Ok(v)) if v.pointer("/agent/interactive_ready").and_then(Value::as_bool) == Some(true) => return Ok(()),
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err(match r {
                Ok(Err(e)) => e,
                _ => "agent tidak siap".into(),
            });
        }
        tokio::time::sleep(READY_POLL.min(deadline - Instant::now())).await;
    }
}

const TOO_SLOW: &str = "waktu habis";

/// Launches `spec` as agent `name`; returns `(workspace_id, pane_id)`. `on_created` gets
/// the ids as soon as the space exists. Bounded: `START_BUDGET` until the agent is started,
/// then `PROMPT_BUDGET` for readiness and the prompt.
pub async fn launch(
    api: &dyn HerdrApi,
    name: &str,
    spec: &TaskSpec,
    on_created: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<(String, String), LaunchFailure> {
    launch_in(api, name, spec, None, on_created).await
}

/// `launch` with the pane's `CLAUDE_CONFIG_DIR` set to `config_dir`: through the `env` of
/// `workspace.create`, or typed into the shell of a worktree pane (`worktree.create` has no
/// `env`). The agent starts only after that.
pub async fn launch_in(
    api: &dyn HerdrApi,
    name: &str,
    spec: &TaskSpec,
    config_dir: Option<&str>,
    on_created: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<(String, String), LaunchFailure> {
    let s = spec.session.as_str();
    let start_deadline = Instant::now() + START_BUDGET;
    let (call, what) = match &spec.branch {
        Some(branch) => (
            api.call(s, "worktree.create", json!({ "branch": branch, "cwd": spec.cwd, "focus": false })),
            "gagal membuat worktree",
        ),
        None => {
            let mut params = json!({ "cwd": spec.cwd, "label": spec.title, "focus": false });
            if let Some(d) = config_dir {
                params["env"] = json!({ "CLAUDE_CONFIG_DIR": d });
            }
            (api.call(s, "workspace.create", params), "gagal membuat space")
        }
    };
    let created = timeout_at(start_deadline, call)
        .await
        .unwrap_or_else(|_| Err(TOO_SLOW.into()))
        .map_err(|e| LaunchFailure::before_space(format!("{what}: {e}")))?;
    let (ws, pane) = created_ids(&created)
        .ok_or_else(|| LaunchFailure::before_space("pane awal space baru tidak ditemukan".into()))?;
    on_created(&ws, &pane);
    let ids = Some((ws.clone(), pane.clone()));
    let fail = |(message, agent_started): (String, bool)| LaunchFailure { message, ids: ids.clone(), agent_started };
    if spec.branch.is_some()
        && let Err(e) = set_config_dir(api, s, &pane, config_dir).await
    {
        return Err(fail((format!("gagal mengatur CLAUDE_CONFIG_DIR: {e}"), false)));
    }
    let args = (!spec.args.is_empty()).then_some(spec.args.as_slice());
    start_inner(api, s, &pane, name, &spec.agent, args, &spec.prompt, start_deadline).await.map_err(fail)?;
    Ok((ws, pane))
}

/// Starts agent `name` of `kind` in an existing pane and sends `prompt`; `args` go to
/// `agent.start` only when not empty. Same budgets and retries as `launch`. The error is
/// the message alone.
pub async fn start_in_pane(
    api: &dyn HerdrApi,
    session: &str,
    pane: &str,
    name: &str,
    kind: &str,
    args: &[String],
    prompt: &str,
) -> Result<(), String> {
    let args = (!args.is_empty()).then_some(args);
    start_inner(api, session, pane, name, kind, args, prompt, Instant::now() + START_BUDGET)
        .await
        .map_err(|(m, _)| m)
}

/// `agent.start` (until `start_deadline`), readiness and the prompt. The error carries
/// whether the agent may be running in the pane.
#[allow(clippy::too_many_arguments)]
async fn start_inner(
    api: &dyn HerdrApi,
    s: &str,
    pane: &str,
    name: &str,
    kind: &str,
    args: Option<&[String]>,
    prompt: &str,
    start_deadline: Instant,
) -> Result<(), (String, bool)> {
    let mut params = json!({ "name": name, "kind": kind, "pane_id": pane });
    if let Some(a) = args {
        params["args"] = json!(a);
    }
    let started = timeout_at(start_deadline, api.call(s, "agent.start", params))
        .await
        .unwrap_or_else(|_| Err(TOO_SLOW.into()))
        // A slow reply may still have started the agent: count it as started to stay safe.
        .map_err(|e| (format!("gagal menjalankan agent: {e}"), e == TOO_SLOW))?;
    let deadline = Instant::now() + PROMPT_BUDGET;
    let pending = started.pointer("/agent/launch_pending").and_then(Value::as_bool) == Some(true);
    if pending {
        wait_ready(api, s, pane, deadline).await.map_err(|e| (format!("agent tidak siap: {e}"), true))?;
    }
    let prompt = json!({ "target": pane, "text": prompt });
    loop {
        let r = timeout_at(deadline, api.call(s, "agent.prompt", prompt.clone()))
            .await
            .unwrap_or_else(|_| Err(TOO_SLOW.into()));
        match r {
            Ok(_) => return Ok(()),
            // Ready per agent.get but not yet accepting a prompt: try again shortly.
            Err(e) if not_ready(&e) && Instant::now() + READY_POLL < deadline => {
                tokio::time::sleep(READY_POLL).await;
            }
            Err(e) => return Err((format!("gagal mengirim prompt: {e}"), true)),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;

    /// A reply that never arrives.
    pub(crate) const HANG: &str = "__hang__";

    /// Replies per method (a queue per method, the last reply repeats); unknown methods
    /// reply `{}`. Records every call.
    #[derive(Default)]
    pub(crate) struct FakeApi {
        replies: Mutex<HashMap<String, VecDeque<Result<Value, String>>>>,
        pub(crate) calls: Mutex<Vec<(String, String, Value)>>,
    }

    impl FakeApi {
        pub(crate) fn with(r: &[(&str, Value)]) -> Self {
            let api = Self::default();
            for (m, v) in r {
                api.reply(m, Ok(v.clone()));
            }
            api
        }

        pub(crate) fn reply(&self, method: &str, r: Result<Value, String>) {
            self.replies.lock().unwrap().entry(method.into()).or_default().push_back(r);
        }

        /// Replaces every queued reply of `method`.
        pub(crate) fn set(&self, method: &str, r: Result<Value, String>) {
            self.replies.lock().unwrap().insert(method.into(), VecDeque::from([r]));
        }

        pub(crate) fn methods(&self) -> Vec<String> {
            self.calls.lock().unwrap().iter().map(|c| c.1.clone()).collect()
        }

        pub(crate) fn count(&self, method: &str) -> usize {
            self.calls.lock().unwrap().iter().filter(|c| c.1 == method).count()
        }
    }

    impl HerdrApi for FakeApi {
        fn call<'a>(&'a self, session: &'a str, method: &'a str, params: Value) -> BoxFuture<'a, Result<Value, String>> {
            self.calls.lock().unwrap().push((session.into(), method.into(), params));
            let r = {
                let mut map = self.replies.lock().unwrap();
                match map.get_mut(method) {
                    Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                    Some(q) => q.front().cloned().unwrap_or(Ok(json!({}))),
                    None => Ok(json!({})),
                }
            };
            Box::pin(async move {
                if r.as_ref().is_err_and(|e| e == HANG) {
                    std::future::pending::<()>().await;
                }
                r
            })
        }
    }

    fn spec_with_branch(b: &str) -> TaskSpec {
        TaskSpec { branch: Some(b.into()), ..spec() }
    }

    fn spec() -> TaskSpec {
        TaskSpec {
            title: "judul tugas".into(),
            prompt: "balas OK; $(echo x)".into(),
            session: "s1".into(),
            cwd: "/repo".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn launch_with_branch_uses_worktree_then_agent() {
        let api = FakeApi::with(&[("worktree.create", json!({"workspace": {"workspace_id": "w9"}, "pane_id": "p9"}))]);
        let (w, p) = launch(&api, "t1", &spec_with_branch("fix-x"), &|_, _| {}).await.unwrap();
        assert_eq!((w.as_str(), p.as_str()), ("w9", "p9"));
        assert_eq!(api.methods(), ["worktree.create", "agent.start", "agent.prompt"]);
        let calls = api.calls.lock().unwrap();
        assert_eq!(calls[0].2, json!({"branch": "fix-x", "cwd": "/repo", "focus": false}));
        assert_eq!(calls[1].2, json!({"name": "t1", "kind": "claude", "pane_id": "p9"}));
        // The prompt goes out verbatim as text, aimed at the pane.
        assert_eq!(calls[2].2, json!({"target": "p9", "text": "balas OK; $(echo x)"}));
        assert!(calls.iter().all(|c| c.0 == "s1"));
    }

    #[tokio::test]
    async fn launch_passes_args_only_when_set() {
        let api = FakeApi::with(&[("workspace.create", json!({"workspace": {"workspace_id": "w"}, "root_pane": {"pane_id": "p"}}))]);
        launch(&api, "t", &spec(), &|_, _| {}).await.unwrap();
        assert_eq!(api.calls.lock().unwrap()[1].2, json!({"name": "t", "kind": "claude", "pane_id": "p"}));
        let api = FakeApi::with(&[("workspace.create", json!({"workspace": {"workspace_id": "w"}, "root_pane": {"pane_id": "p"}}))]);
        let with = TaskSpec { args: vec!["--agent".into(), "studio-fe-assistant".into()], ..spec() };
        launch(&api, "t", &with, &|_, _| {}).await.unwrap();
        assert_eq!(
            api.calls.lock().unwrap()[1].2,
            json!({"name": "t", "kind": "claude", "pane_id": "p", "args": ["--agent", "studio-fe-assistant"]})
        );
    }

    #[tokio::test(start_paused = true)]
    async fn launch_without_branch_waits_for_a_pending_agent() {
        let api = FakeApi::with(&[
            ("workspace.create", json!({"workspace": {"workspace_id": "w2"}, "root_pane": {"pane_id": "w2:p1"}})),
            ("agent.start", json!({"agent": {"launch_pending": true}})),
        ]);
        api.reply("agent.get", Ok(json!({"agent": {"interactive_ready": false}})));
        api.reply("agent.get", Ok(json!({"agent": {"interactive_ready": true}})));
        api.reply("agent.prompt", Err("agent_not_ready: agent w2:p1 is not an active named agent".into()));
        api.reply("agent.prompt", Ok(json!({})));
        let (w, p) = launch(&api, "t2", &spec(), &|_, _| {}).await.unwrap();
        assert_eq!((w.as_str(), p.as_str()), ("w2", "w2:p1"));
        assert_eq!(
            api.methods(),
            ["workspace.create", "agent.start", "agent.get", "agent.get", "agent.prompt", "agent.prompt"]
        );
        assert_eq!(api.calls.lock().unwrap()[0].2, json!({"cwd": "/repo", "label": "judul tugas", "focus": false}));
    }

    #[tokio::test(start_paused = true)]
    async fn launch_errors_are_reported_in_indonesian() {
        let none = |_: &str, _: &str| {};
        let api = FakeApi::default();
        api.reply("workspace.create", Err("not_git_worktree: x".into()));
        let e = launch(&api, "t", &spec(), &none).await.unwrap_err();
        assert_eq!(e, LaunchFailure::before_space("gagal membuat space: not_git_worktree: x".into()));
        let api = FakeApi::with(&[("workspace.create", json!({"workspace": {"workspace_id": "w"}}))]);
        assert_eq!(launch(&api, "t", &spec(), &none).await.unwrap_err().message, "pane awal space baru tidak ditemukan");
        let api = FakeApi::with(&[
            ("workspace.create", json!({"workspace": {"workspace_id": "w"}, "root_pane": {"pane_id": "p"}})),
            ("agent.start", json!({"agent": {"launch_pending": true}})),
            ("agent.get", json!({"agent": {"interactive_ready": false}})),
        ]);
        let t0 = Instant::now();
        let e = launch(&api, "t", &spec(), &none).await.unwrap_err();
        assert_eq!(e.message, "agent tidak siap: agent tidak siap");
        assert!(e.agent_started);
        assert_eq!(e.ids, Some(("w".into(), "p".into())));
        assert!(t0.elapsed() <= PROMPT_BUDGET + Duration::from_secs(1));
        assert_eq!(api.count("agent.prompt"), 0, "no prompt to an agent that never got ready");
        // agent.start itself failing: nothing runs in the pane.
        let api = FakeApi::with(&[("workspace.create", json!({"workspace": {"workspace_id": "w"}, "root_pane": {"pane_id": "p"}}))]);
        api.reply("agent.start", Err("pane_busy: x".into()));
        let e = launch(&api, "t", &spec(), &none).await.unwrap_err();
        assert!(!e.agent_started);
        assert_eq!(e.ids, Some(("w".into(), "p".into())));
    }

    #[tokio::test(start_paused = true)]
    async fn launch_is_bounded_and_reports_the_space_early() {
        let seen = Mutex::new(Vec::new());
        let record = |w: &str, p: &str| seen.lock().unwrap().push((w.to_string(), p.to_string()));
        // The prompt never answers: the launch still ends within both budgets.
        let api = FakeApi::with(&[("workspace.create", json!({"workspace": {"workspace_id": "w"}, "root_pane": {"pane_id": "p"}}))]);
        api.reply("agent.prompt", Err(HANG.into()));
        let t0 = Instant::now();
        let e = launch(&api, "t", &spec(), &record).await.unwrap_err();
        assert!(t0.elapsed() <= START_BUDGET + PROMPT_BUDGET);
        assert_eq!(e.message, "gagal mengirim prompt: waktu habis");
        assert!(e.agent_started);
        assert_eq!(*seen.lock().unwrap(), [("w".to_string(), "p".to_string())]);
        // A space that never gets created.
        let api = FakeApi::default();
        api.reply("workspace.create", Err(HANG.into()));
        let e = launch(&api, "t", &spec(), &record).await.unwrap_err();
        assert_eq!(e, LaunchFailure::before_space("gagal membuat space: waktu habis".into()));
    }
}
