use crate::herdr::{EventEnvelope, HerdrError};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

impl AgentStatus {
    fn parse(s: &str) -> Self {
        match s {
            "idle" => Self::Idle,
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    pub checkout_path: String,
    pub is_linked_worktree: bool,
    pub repo_key: String,
    pub repo_name: String,
    pub repo_root: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub number: u32,
    pub label: String,
    pub agent_status: AgentStatus,
    pub active_tab_id: String,
    pub focused: bool,
    pub worktree: Option<WorktreeInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: String,
    pub workspace_id: String,
    pub label: Option<String>,
    pub number: u32,
    pub pane_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pane {
    pub id: String,
    pub tab_id: String,
    pub workspace_id: String,
    pub agent: Option<String>,
    pub agent_status: AgentStatus,
    pub title: Option<String>,
    pub focused: bool,
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub name: String,
    /// herdr server version, e.g. "0.8.0".
    pub version: Option<String>,
    pub protocol: u32,
    pub workspaces: Vec<Workspace>,
    pub tabs: Vec<Tab>,
    pub panes: Vec<Pane>,
    pub focused_workspace_id: Option<String>,
    pub focused_tab_id: Option<String>,
    pub focused_pane_id: Option<String>,
    pub layout_area: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Updated,
    NeedsResync,
    Ignored,
}

fn bad(msg: impl Into<String>) -> HerdrError {
    HerdrError::Protocol(msg.into())
}

fn req_str(v: &Value, key: &str, what: &str) -> Result<String, HerdrError> {
    str_of(v, key).ok_or_else(|| bad(format!("{what}: missing {key}")))
}

fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(String::from)
}

fn u32_of(v: &Value, key: &str) -> u32 {
    v.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

fn status_of(v: &Value) -> AgentStatus {
    v.get("agent_status").and_then(Value::as_str).map_or(AgentStatus::Unknown, AgentStatus::parse)
}

fn bool_of(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn rect_of(v: &Value) -> Option<Rect> {
    let n = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| u16::try_from(n).ok());
    Some(Rect { x: n("x")?, y: n("y")?, width: n("width")?, height: n("height")? })
}

fn worktree_of(v: &Value) -> Option<WorktreeInfo> {
    let w = v.get("worktree")?;
    Some(WorktreeInfo {
        checkout_path: str_of(w, "checkout_path")?,
        is_linked_worktree: bool_of(w, "is_linked_worktree"),
        repo_key: str_of(w, "repo_key")?,
        repo_name: str_of(w, "repo_name")?,
        repo_root: str_of(w, "repo_root")?,
    })
}

impl SessionView {
    /// `snapshot` is the content of `result.snapshot`.
    pub fn from_snapshot(name: &str, snapshot: &Value) -> Result<SessionView, HerdrError> {
        let workspaces = array(snapshot, "workspaces")
            .iter()
            .map(|w| {
                Ok(Workspace {
                    id: req_str(w, "workspace_id", "workspace")?,
                    number: u32_of(w, "number"),
                    label: str_of(w, "label").unwrap_or_default(),
                    agent_status: status_of(w),
                    active_tab_id: str_of(w, "active_tab_id").unwrap_or_default(),
                    focused: bool_of(w, "focused"),
                    worktree: worktree_of(w),
                })
            })
            .collect::<Result<Vec<_>, HerdrError>>()?;

        let tabs = array(snapshot, "tabs")
            .iter()
            .map(|t| {
                Ok(Tab {
                    id: req_str(t, "tab_id", "tab")?,
                    workspace_id: req_str(t, "workspace_id", "tab")?,
                    label: str_of(t, "label"),
                    number: u32_of(t, "number"),
                    pane_count: u32_of(t, "pane_count"),
                })
            })
            .collect::<Result<Vec<_>, HerdrError>>()?;

        // Only agent panes carry `agent`/title in `agents[]`; plain panes get neither.
        let agents: HashMap<&str, &Value> = array(snapshot, "agents")
            .iter()
            .filter_map(|a| Some((a.get("pane_id")?.as_str()?, a)))
            .collect();
        let panes = array(snapshot, "panes")
            .iter()
            .map(|p| {
                let id = req_str(p, "pane_id", "pane")?;
                let agent_row = agents.get(id.as_str()).copied();
                let agent = agent_row.and_then(|a| str_of(a, "agent")).or_else(|| str_of(p, "agent"));
                let title = agent_row
                    .and_then(|a| str_of(a, "terminal_title_stripped"))
                    .filter(|t| !t.is_empty());
                Ok(Pane {
                    tab_id: req_str(p, "tab_id", "pane")?,
                    workspace_id: req_str(p, "workspace_id", "pane")?,
                    agent,
                    agent_status: agent_row.map_or_else(|| status_of(p), status_of),
                    title,
                    focused: bool_of(p, "focused"),
                    cwd: str_of(p, "cwd"),
                    id,
                })
            })
            .collect::<Result<Vec<_>, HerdrError>>()?;

        let focused_tab_id = str_of(snapshot, "focused_tab_id");
        let layout_area = array(snapshot, "layouts")
            .iter()
            .find(|l| focused_tab_id.is_some() && str_of(l, "tab_id") == focused_tab_id)
            .and_then(|l| l.get("area"))
            .and_then(rect_of);

        Ok(SessionView {
            name: name.to_string(),
            version: str_of(snapshot, "version"),
            protocol: u32_of(snapshot, "protocol"),
            workspaces,
            tabs,
            panes,
            focused_workspace_id: str_of(snapshot, "focused_workspace_id"),
            focused_tab_id,
            focused_pane_id: str_of(snapshot, "focused_pane_id"),
            layout_area,
        })
    }

    fn focus_pane(&mut self, id: String) {
        for p in &mut self.panes {
            p.focused = p.id == id;
        }
        self.focused_pane_id = Some(id);
    }

    pub fn apply(&mut self, ev: &EventEnvelope) -> Applied {
        let d = &ev.data;
        match ev.event.as_str() {
            "workspace_focused" => {
                let Some(id) = str_of(d, "workspace_id") else { return Applied::Ignored };
                for w in &mut self.workspaces {
                    w.focused = w.id == id;
                }
                self.focused_workspace_id = Some(id);
                // Focused tab/pane/layout now belong to another workspace; refresh from snapshot.
                Applied::NeedsResync
            }
            "tab_focused" => {
                let Some(id) = str_of(d, "tab_id") else { return Applied::Ignored };
                if let Some(ws) = str_of(d, "workspace_id") {
                    if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == ws) {
                        w.active_tab_id = id.clone();
                    }
                }
                self.focused_tab_id = Some(id);
                // layout_area still describes the previous tab; refresh from snapshot.
                Applied::NeedsResync
            }
            "pane_focused" => {
                let Some(id) = str_of(d, "pane_id") else { return Applied::Ignored };
                self.focus_pane(id);
                Applied::Updated
            }
            "pane_updated" => {
                let Some(pv) = d.get("pane") else { return Applied::Ignored };
                let Some(id) = str_of(pv, "pane_id") else { return Applied::Ignored };
                let Some(pane) = self.panes.iter_mut().find(|p| p.id == id) else {
                    return Applied::NeedsResync;
                };
                if pv.get("agent_status").is_some() {
                    pane.agent_status = status_of(pv);
                }
                if let Some(a) = str_of(pv, "agent") {
                    pane.agent = Some(a);
                }
                if pane.agent.is_some() {
                    if let Some(t) = str_of(pv, "terminal_title_stripped") {
                        pane.title = Some(t).filter(|t| !t.is_empty());
                    }
                }
                if let Some(c) = str_of(pv, "cwd") {
                    pane.cwd = Some(c);
                }
                match pv.get("focused").and_then(Value::as_bool) {
                    Some(true) => self.focus_pane(id),
                    Some(false) => pane.focused = false,
                    None => {}
                }
                Applied::Updated
            }
            "layout_updated" => {
                let Some(l) = d.get("layout") else { return Applied::Ignored };
                let tab = str_of(l, "tab_id");
                if tab.is_none() || tab != self.focused_tab_id {
                    return Applied::Ignored;
                }
                match l.get("area").and_then(rect_of) {
                    Some(r) => {
                        self.layout_area = Some(r);
                        Applied::Updated
                    }
                    None => Applied::Ignored,
                }
            }
            "workspace_created" | "workspace_closed" | "workspace_moved" | "workspace_reordered"
            | "workspace_renamed" | "workspace_updated" | "tab_created" | "tab_closed"
            | "tab_moved" | "tab_reordered" | "tab_renamed" | "pane_created" | "pane_closed"
            | "pane_moved" | "pane_reordered" | "pane_renamed" => Applied::NeedsResync,
            e if e.starts_with("worktree_") => Applied::NeedsResync,
            _ => Applied::Ignored,
        }
    }
}

/// Panes present in both views whose status differs: `(pane_id, before, after)`.
pub fn status_transitions(
    before: &SessionView,
    after: &SessionView,
) -> Vec<(String, AgentStatus, AgentStatus)> {
    let old: HashMap<&str, AgentStatus> =
        before.panes.iter().map(|p| (p.id.as_str(), p.agent_status)).collect();
    after
        .panes
        .iter()
        .filter_map(|p| {
            let b = *old.get(p.id.as_str())?;
            (b != p.agent_status).then(|| (p.id.clone(), b, p.agent_status))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE_WORKSPACES: usize = 67;
    const FIXTURE_LINKED_WORKTREES: usize = 5;
    const PANE: &str = "w1:p1";
    const TAB: &str = "w1:t1";
    const WS: &str = "w1";

    fn fixture(name: &str) -> Value {
        let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }
    fn small() -> SessionView {
        SessionView::from_snapshot("hs-small", &fixture("snapshot_small.json")).unwrap()
    }
    fn env(event: &str, data: Value) -> EventEnvelope {
        EventEnvelope { event: event.into(), data }
    }

    #[test]
    fn builds_view_from_large_snapshot() {
        let v = SessionView::from_snapshot("work-23-nov", &fixture("snapshot_large.json")).unwrap();
        assert_eq!(v.workspaces.len(), FIXTURE_WORKSPACES);
        assert_eq!(
            v.workspaces
                .iter()
                .filter(|w| w.worktree.as_ref().is_some_and(|t| t.is_linked_worktree))
                .count(),
            FIXTURE_LINKED_WORKTREES
        );
        assert_eq!(v.protocol, 19);
        assert_eq!(v.version.as_deref(), Some("0.8.0"));
        assert!(v.layout_area.is_some());
        assert!(v.panes.iter().any(|p| p.agent.is_some() && p.title.is_some()));
    }

    #[test]
    fn builds_small_view() {
        let v = small();
        assert_eq!(v.workspaces.len(), 1);
        assert_eq!(v.tabs[0].id, TAB);
        assert_eq!(v.tabs[0].label.as_deref(), Some("1"));
        assert_eq!(v.tabs[0].pane_count, 1);
        assert_eq!(v.focused_pane_id.as_deref(), Some(PANE));
        assert_eq!(v.layout_area, Some(Rect { x: 26, y: 1, width: 54, height: 23 }));
        assert_eq!(v.panes[0].title, None);
        assert_eq!(v.panes[0].agent_status, AgentStatus::Unknown);
    }

    #[test]
    fn pane_updated_changes_status_in_place() {
        let mut v = small();
        let ev = env(
            "pane_updated",
            json!({"pane": {"pane_id": PANE, "agent_status": "blocked", "focused": true, "tab_id": TAB, "workspace_id": WS}}),
        );
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.panes.iter().find(|p| p.id == PANE).unwrap().agent_status, AgentStatus::Blocked);
    }

    #[test]
    fn pane_updated_sets_agent_title() {
        let mut v = small();
        let ev = env(
            "pane_updated",
            json!({"pane": {"pane_id": PANE, "agent": "claude", "terminal_title_stripped": "Work", "agent_status": "working"}}),
        );
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.panes[0].title.as_deref(), Some("Work"));
        assert_eq!(v.panes[0].agent.as_deref(), Some("claude"));
    }

    #[test]
    fn pane_updated_unknown_pane_resyncs() {
        let mut v = small();
        let ev = env("pane_updated", json!({"pane": {"pane_id": "w9:p9", "agent_status": "idle"}}));
        assert!(matches!(v.apply(&ev), Applied::NeedsResync));
    }

    #[test]
    fn focus_events_update_focus() {
        let mut v = small();
        assert!(matches!(
            v.apply(&env("workspace_focused", json!({"workspace_id": "w7"}))),
            Applied::NeedsResync
        ));
        assert_eq!(v.focused_workspace_id.as_deref(), Some("w7"));
        assert!(!v.workspaces[0].focused);
        assert!(matches!(
            v.apply(&env("tab_focused", json!({"tab_id": "w1:t2", "workspace_id": WS}))),
            Applied::NeedsResync
        ));
        assert_eq!(v.focused_tab_id.as_deref(), Some("w1:t2"));
        assert_eq!(v.workspaces[0].active_tab_id, "w1:t2");
        assert!(matches!(
            v.apply(&env("pane_focused", json!({"pane_id": "zz", "workspace_id": WS}))),
            Applied::Updated
        ));
        assert_eq!(v.focused_pane_id.as_deref(), Some("zz"));
        assert!(!v.panes[0].focused);
    }

    #[test]
    fn pane_updated_focused_moves_focus() {
        let mut v = small();
        let mut extra = v.panes[0].clone();
        extra.id = "w1:p2".into();
        extra.focused = false;
        v.panes.push(extra);
        let ev = env("pane_updated", json!({"pane": {"pane_id": "w1:p2", "focused": true}}));
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert!(!v.panes[0].focused && v.panes[1].focused);
        assert_eq!(v.focused_pane_id.as_deref(), Some("w1:p2"));
    }

    #[test]
    fn unknown_status_string_is_unknown() {
        let mut v = small();
        v.panes[0].agent_status = AgentStatus::Idle;
        let ev = env("pane_updated", json!({"pane": {"pane_id": PANE, "agent_status": "weird"}}));
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.panes[0].agent_status, AgentStatus::Unknown);
    }

    #[test]
    fn structural_events_need_resync() {
        assert!(matches!(small().apply(&env("workspace_created", json!({}))), Applied::NeedsResync));
        assert!(matches!(small().apply(&env("tab_moved", json!({}))), Applied::NeedsResync));
        assert!(matches!(small().apply(&env("worktree_added", json!({}))), Applied::NeedsResync));
        assert!(matches!(small().apply(&env("workspace_updated", json!({}))), Applied::NeedsResync));
        assert!(matches!(small().apply(&env("something_else", json!({}))), Applied::Ignored));
    }

    #[test]
    fn layout_updated_sets_area() {
        let mut v = small();
        let ev = env(
            "layout_updated",
            json!({"layout": {"area": {"x":36,"y":1,"width":281,"height":70}, "tab_id": v.focused_tab_id.clone().unwrap(), "panes": [], "splits": []}}),
        );
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.layout_area, Some(Rect { x: 36, y: 1, width: 281, height: 70 }));
    }

    #[test]
    fn layout_updated_other_tab_ignored() {
        let mut v = small();
        let before = v.layout_area;
        let ev = env("layout_updated", json!({"layout": {"area": {"x":1,"y":1,"width":2,"height":3}, "tab_id": "w9:t1"}}));
        assert!(matches!(v.apply(&ev), Applied::Ignored));
        assert_eq!(v.layout_area, before);
    }

    #[test]
    fn transitions_detected() {
        let before = {
            let mut v = small();
            v.panes[0].agent_status = AgentStatus::Working;
            v
        };
        let mut after = before.clone();
        after.panes[0].agent_status = AgentStatus::Done;
        assert_eq!(
            status_transitions(&before, &after),
            vec![(PANE.to_string(), AgentStatus::Working, AgentStatus::Done)]
        );
        assert!(status_transitions(&before, &before).is_empty());
    }

    #[test]
    fn bad_snapshot_is_protocol_error() {
        assert!(matches!(
            SessionView::from_snapshot("x", &json!({"workspaces": [{}]})),
            Err(HerdrError::Protocol(_))
        ));
    }

    #[test]
    fn view_large_json_fixture() {
        let v = SessionView::from_snapshot("work-23-nov", &fixture("snapshot_large.json")).unwrap();
        let text = serde_json::to_string_pretty(&v).unwrap() + "\n";
        let path = format!("{}/../src/lib/fixtures/view_large.json", env!("CARGO_MANIFEST_DIR"));
        if std::env::var("UPDATE_VIEW_FIXTURE").is_ok() {
            std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "run with UPDATE_VIEW_FIXTURE=1");
        assert!(text.contains("\"focusedWorkspaceId\""));
    }
}
