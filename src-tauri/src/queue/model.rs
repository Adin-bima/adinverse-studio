//! Queue data: tasks as stored in `queue.json`, plus the pure rules on them.

use crate::model::AgentStatus;
use crate::studio::personas::{Role, persona};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const QUEUE_FILE: &str = "queue.json";
/// Finished tasks (done, failed, cancelled) kept in the file; older ones are dropped.
pub const KEEP_FINISHED: usize = 50;
pub const DEFAULT_AGENT: &str = "claude";
const MAX_TITLE: usize = 300;
/// Below the control line limit (64 KiB), with room for the rest of the frame.
const MAX_PROMPT: usize = 32 * 1024;

fn default_agent() -> String {
    DEFAULT_AGENT.into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSpec {
    pub title: String,
    pub prompt: String,
    pub session: String,
    pub cwd: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default = "default_agent")]
    pub agent: String,
    /// Extra arguments for the agent command (`agent.start` `args`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Studio assistant persona (e.g. `fe-assistant`): the task takes that field's assistant
    /// slot and runs as `claude --agent studio-<persona>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
}

impl Default for TaskSpec {
    fn default() -> Self {
        Self {
            title: String::new(),
            prompt: String::new(),
            session: String::new(),
            cwd: String::new(),
            branch: None,
            agent: default_agent(),
            args: Vec::new(),
            persona: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TaskState {
    Queued,
    Launching,
    Active,
    Done,
    Failed { message: String },
    Cancelled,
    /// A state written by a newer version. Counted as running (it may hold an agent), so
    /// it never lets more tasks start than allowed.
    #[serde(other)]
    Unknown,
}

impl TaskState {
    /// Holds a queue slot (counts against the active limit).
    pub fn is_running(&self) -> bool {
        matches!(self, TaskState::Launching | TaskState::Active | TaskState::Unknown)
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, TaskState::Done | TaskState::Failed { .. } | TaskState::Cancelled)
    }

    /// Short name for the CLI list.
    pub fn label(&self) -> &'static str {
        match self {
            TaskState::Queued => "antre",
            TaskState::Launching => "meluncur",
            TaskState::Active => "jalan",
            TaskState::Done => "selesai",
            TaskState::Failed { .. } => "gagal",
            TaskState::Cancelled => "batal",
            TaskState::Unknown => "tidak dikenal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedTask {
    pub id: String,
    pub spec: TaskSpec,
    pub state: TaskState,
    pub created: DateTime<Local>,
    pub launched: Option<DateTime<Local>>,
    pub finished: Option<DateTime<Local>>,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    /// The agent was seen `working`/`blocked` since launch; going idle after that means done.
    #[serde(default)]
    pub seen_working: bool,
    /// herdr confirmed the agent ready and the prompt went out (launch succeeded).
    #[serde(default)]
    pub agent_ready: bool,
    /// A problem worth showing on a task that still runs (e.g. the prompt did not go out).
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueueFile {
    pub version: u32,
    pub tasks: Vec<QueuedTask>,
    pub paused: bool,
}

impl Default for QueueFile {
    fn default() -> Self {
        Self { version: crate::datafile::FILE_VERSION, tasks: Vec::new(), paused: false }
    }
}

impl QueueFile {
    /// 1-based position among the queued tasks.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.tasks
            .iter()
            .filter(|t| t.state == TaskState::Queued)
            .position(|t| t.id == id)
            .map(|i| i + 1)
    }

    /// The next task to launch (oldest queued).
    pub fn head(&self) -> Option<&QueuedTask> {
        self.tasks.iter().find(|t| t.state == TaskState::Queued)
    }

    pub fn running(&self) -> usize {
        self.tasks.iter().filter(|t| t.state.is_running()).count()
    }

    pub fn queued(&self) -> usize {
        self.tasks.iter().filter(|t| t.state == TaskState::Queued).count()
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut QueuedTask> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    /// Drops the oldest finished tasks beyond `KEEP_FINISHED`.
    pub fn prune(&mut self) {
        let finished = self.tasks.iter().filter(|t| t.state.is_finished()).count();
        let mut drop = finished.saturating_sub(KEEP_FINISHED);
        self.tasks.retain(|t| {
            if drop > 0 && t.state.is_finished() {
                drop -= 1;
                false
            } else {
                true
            }
        });
    }
}

/// Feeds the agent status of an `Active` task's pane. Working or blocked marks the agent as
/// busy; idle or done after that finishes the task. True when the task became `Done` (its
/// slot is free).
pub fn on_status(task: &mut QueuedTask, pane_status: AgentStatus, seen_working: &mut bool) -> bool {
    if task.state != TaskState::Active {
        return false;
    }
    match pane_status {
        AgentStatus::Working | AgentStatus::Blocked => {
            *seen_working = true;
            false
        }
        AgentStatus::Idle | AgentStatus::Done if *seen_working => {
            task.state = TaskState::Done;
            task.finished = Some(Local::now());
            true
        }
        _ => false,
    }
}

fn base36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(D[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// `t<base36 seconds>`, with `-2`, `-3`… when taken.
pub fn new_id(now: DateTime<Local>, existing: &[QueuedTask]) -> String {
    let base = format!("t{}", base36(now.timestamp().max(0) as u64));
    let taken = |id: &str| existing.iter().any(|t| t.id == id);
    if !taken(&base) {
        return base;
    }
    (2u32..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).unwrap_or(base)
}

/// Herdr session names as the app creates them, plus anything without separators.
fn valid_session(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && s != "."
        && s != ".."
}

/// Git branch names that are safe to hand to herdr (no option look-alikes, no ref syntax).
pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && !b.starts_with('-')
        && !b.starts_with('/')
        && !b.ends_with('/')
        && !b.ends_with('.')
        && !b.ends_with(".lock")
        && !b.contains("..")
        && !b.contains("//")
        && !b.contains("@{")
        && b.chars().all(|c| !c.is_control() && !c.is_whitespace() && !"~^:?*[\\".contains(c))
        && b.split('/').all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
}

fn valid_agent(a: &str) -> bool {
    !a.is_empty() && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// Trims and checks a spec. The prompt is kept exactly as given (it is sent as text, never
/// through a shell). `cwd` must be an existing absolute folder.
pub fn validate_spec(mut s: TaskSpec) -> Result<TaskSpec, String> {
    s.title = s.title.trim().to_string();
    s.session = s.session.trim().to_string();
    s.cwd = s.cwd.trim().to_string();
    s.agent = s.agent.trim().to_string();
    s.branch = s.branch.map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    if s.agent.is_empty() {
        s.agent = default_agent();
    }
    s.persona = s.persona.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let Some(p) = &s.persona {
        if !persona(p).is_some_and(|d| d.role == Role::Assistant) {
            return Err("Persona antrean harus asisten (mis. fe-assistant)".into());
        }
        if s.agent != DEFAULT_AGENT {
            return Err("Persona hanya untuk agent claude".into());
        }
    }
    if s.title.is_empty() {
        return Err("judul tidak boleh kosong".into());
    }
    if s.title.chars().count() > MAX_TITLE {
        return Err(format!("judul maksimal {MAX_TITLE} karakter"));
    }
    if s.prompt.trim().is_empty() {
        return Err("prompt tidak boleh kosong".into());
    }
    if s.prompt.len() > MAX_PROMPT {
        return Err("prompt maksimal 32 KB".into());
    }
    if !valid_session(&s.session) {
        return Err(format!("nama session tidak valid: {}", s.session));
    }
    let cwd = Path::new(&s.cwd);
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(format!("folder {} tidak ada", s.cwd));
    }
    if let Some(b) = &s.branch
        && !valid_branch(b)
    {
        return Err(format!("nama branch tidak valid: {b}"));
    }
    if !valid_agent(&s.agent) {
        return Err(format!("nama agent tidak valid: {}", s.agent));
    }
    Ok(s)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn task(id: &str, state: TaskState) -> QueuedTask {
        QueuedTask {
            id: id.into(),
            spec: TaskSpec { title: format!("judul {id}"), prompt: "p".into(), session: "s".into(), cwd: "/".into(), ..Default::default() },
            state,
            created: Local::now(),
            launched: None,
            finished: None,
            workspace_id: None,
            pane_id: None,
            seen_working: false,
            agent_ready: false,
            message: None,
        }
    }

    fn active_task() -> QueuedTask {
        task("t1", TaskState::Active)
    }

    #[test]
    fn task_done_after_working_then_idle() {
        let mut t = active_task();
        let mut seen = false;
        assert!(!on_status(&mut t, AgentStatus::Idle, &mut seen));
        assert!(!on_status(&mut t, AgentStatus::Working, &mut seen));
        assert!(on_status(&mut t, AgentStatus::Done, &mut seen));
        assert!(matches!(t.state, TaskState::Done));
        assert!(t.finished.is_some());
        // Only active tasks change.
        assert!(!on_status(&mut t, AgentStatus::Idle, &mut seen));
        let mut q = task("t2", TaskState::Queued);
        let mut seen = true;
        assert!(!on_status(&mut q, AgentStatus::Idle, &mut seen));
        assert_eq!(q.state, TaskState::Queued);
    }

    #[test]
    fn blocked_counts_as_busy_and_unknown_changes_nothing() {
        let mut t = active_task();
        let mut seen = false;
        assert!(!on_status(&mut t, AgentStatus::Unknown, &mut seen));
        assert!(!seen);
        assert!(!on_status(&mut t, AgentStatus::Blocked, &mut seen));
        assert!(seen);
        assert!(!on_status(&mut t, AgentStatus::Unknown, &mut seen));
        assert!(on_status(&mut t, AgentStatus::Idle, &mut seen));
    }

    #[test]
    fn wire_format() {
        let t = QueuedTask { state: TaskState::Failed { message: "x".into() }, ..task("t1", TaskState::Queued) };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["state"], serde_json::json!({"kind": "failed", "message": "x"}));
        assert_eq!(v["spec"]["agent"], "claude");
        assert!(v.get("workspaceId").is_some());
        let back: QueuedTask = serde_json::from_value(v).unwrap();
        assert_eq!(back, t);
        // Old files without the optional fields still load.
        let spec: TaskSpec =
            serde_json::from_str(r#"{"title":"a","prompt":"b","session":"s","cwd":"/"}"#).unwrap();
        assert_eq!(spec.agent, "claude");
        assert_eq!(spec.branch, None);
    }

    #[test]
    fn positions_head_and_prune() {
        let mut f = QueueFile {
            tasks: vec![
                task("a", TaskState::Active),
                task("b", TaskState::Queued),
                task("c", TaskState::Done),
                task("d", TaskState::Queued),
            ],
            paused: false,
            ..Default::default()
        };
        assert_eq!(f.position("b"), Some(1));
        assert_eq!(f.position("d"), Some(2));
        assert_eq!(f.position("a"), None);
        assert_eq!(f.head().unwrap().id, "b");
        assert_eq!((f.running(), f.queued()), (1, 2));
        for i in 0..KEEP_FINISHED + 3 {
            f.tasks.push(task(&format!("x{i}"), TaskState::Cancelled));
        }
        f.prune();
        assert_eq!(f.tasks.iter().filter(|t| t.state.is_finished()).count(), KEEP_FINISHED);
        // The oldest finished go first; unfinished stay.
        assert!(f.tasks.iter().all(|t| t.id != "c" && t.id != "x0"));
        assert_eq!(f.queued(), 2);
    }

    #[test]
    fn ids_are_unique() {
        let now = Local::now();
        let a = new_id(now, &[]);
        assert!(a.starts_with('t'));
        let b = new_id(now, &[task(&a, TaskState::Queued)]);
        assert_eq!(b, format!("{a}-2"));
    }

    #[test]
    fn newer_file_versions_still_load() {
        let v = serde_json::to_value(QueueFile::default()).unwrap();
        assert_eq!(v["version"], 1);
        let mut t = serde_json::to_value(task("a", TaskState::Queued)).unwrap();
        t["state"] = serde_json::json!({"kind": "parked", "until": "later"});
        let f: QueueFile =
            serde_json::from_value(serde_json::json!({"version": 9, "tasks": [t], "paused": false, "extra": 1})).unwrap();
        assert_eq!(f.tasks[0].state, TaskState::Unknown);
        assert_eq!(f.running(), 1, "an unknown state may hold an agent: it counts");
        // Files written before the version field load as well.
        let old: QueueFile = serde_json::from_str(r#"{"tasks":[],"paused":true}"#).unwrap();
        assert!(old.paused);
    }

    #[test]
    fn spec_validation() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().to_string_lossy().into_owned();
        let ok = TaskSpec {
            title: "  judul tugas  ".into(),
            prompt: " isi; rm -rf / $(x) ".into(),
            session: "hs-test".into(),
            cwd: cwd.clone(),
            branch: Some(" ".into()),
            agent: "".into(),
            ..Default::default()
        };
        let v = validate_spec(ok.clone()).unwrap();
        assert_eq!(v.title, "judul tugas");
        // The prompt is never altered.
        assert_eq!(v.prompt, " isi; rm -rf / $(x) ");
        assert_eq!(v.branch, None);
        assert_eq!(v.agent, "claude");
        let bad = |f: fn(&mut TaskSpec)| {
            let mut s = ok.clone();
            f(&mut s);
            validate_spec(s).unwrap_err()
        };
        assert_eq!(bad(|s| s.title = " ".into()), "judul tidak boleh kosong");
        assert_eq!(bad(|s| s.prompt = "\n".into()), "prompt tidak boleh kosong");
        assert!(bad(|s| s.session = "a/b".into()).starts_with("nama session"));
        assert!(bad(|s| s.session = "-x".into()).starts_with("nama session"));
        assert!(bad(|s| s.cwd = "relatif".into()).starts_with("folder"));
        assert!(bad(|s| s.cwd = "/tidak/ada/sama/sekali".into()).starts_with("folder"));
        assert!(bad(|s| s.branch = Some("--force".into())).starts_with("nama branch"));
        assert!(bad(|s| s.branch = Some("a..b".into())).starts_with("nama branch"));
        assert!(bad(|s| s.branch = Some("a b".into())).starts_with("nama branch"));
        assert!(bad(|s| s.agent = "claude --yolo".into()).starts_with("nama agent"));
        assert_eq!(bad(|s| s.persona = Some("senior-fe".into())), "Persona antrean harus asisten (mis. fe-assistant)");
        assert_eq!(bad(|s| s.persona = Some("tidak-ada".into())), "Persona antrean harus asisten (mis. fe-assistant)");
        assert_eq!(
            bad(|s| {
                s.persona = Some("fe-assistant".into());
                s.agent = "codex".into();
            }),
            "Persona hanya untuk agent claude"
        );
        let mut with_persona = ok.clone();
        with_persona.persona = Some(" fe-assistant ".into());
        assert_eq!(validate_spec(with_persona).unwrap().persona.as_deref(), Some("fe-assistant"));
        let mut blank = ok.clone();
        blank.persona = Some(" ".into());
        assert_eq!(validate_spec(blank).unwrap().persona, None);
        assert!(valid_branch("fix/judul-tugas-42"));
        assert!(!valid_branch("fix/.hidden"));
        assert!(!valid_branch(".x"));
        assert!(!valid_branch("a.lock/b"));
        assert!(valid_branch("v1.2/x.y"));
    }
}
