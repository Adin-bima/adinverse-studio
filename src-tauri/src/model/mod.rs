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
    /// The pane's own name set with `pane.rename`; None when herdr names it.
    pub label: Option<String>,
    pub focused: bool,
    pub cwd: Option<String>,
    /// herdr's per-agent change counter (`agents[].state_change_seq`); 0 for plain panes.
    pub state_change_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitDirection {
    Right,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutPane {
    pub pane_id: String,
    pub rect: Rect,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutSplit {
    pub id: String,
    pub direction: SplitDirection,
    pub ratio: f32,
    pub rect: Rect,
}

/// Pane geometry of one tab, as reported by herdr (`pane.layout` / `layout_updated`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabLayout {
    pub tab_id: String,
    pub workspace_id: String,
    pub area: Rect,
    pub panes: Vec<LayoutPane>,
    pub splits: Vec<LayoutSplit>,
    pub zoomed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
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
    /// Equals `layout.area`.
    pub layout_area: Option<Rect>,
    /// Layout of the focused tab.
    pub layout: Option<TabLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Updated,
    NeedsResync,
    Ignored,
}

/// `layout_updated` carries the full `panes[]` + `splits[]` (herdr 0.8, protocol 19).
pub const LAYOUT_EVENT_HAS_PANES: bool = true;

fn bad(msg: impl Into<String>) -> HerdrError {
    HerdrError::Protocol(msg.into())
}

fn req_str(v: &Value, key: &str, what: &str) -> Result<String, HerdrError> {
    str_of(v, key).ok_or_else(|| bad(format!("{what}: missing {key}")))
}

/// Agent title without the leading status glyphs agents animate in their terminal
/// title (Claude's `◐◑◒◓`/`✳`, braille spinners of other CLIs). A spinner frame is
/// not a change: without this every frame (about 10 a second per working agent)
/// would rebuild and re-send the whole session view.
fn agent_title(raw: Option<String>) -> Option<String> {
    let t = raw?;
    let spinner = |c: char| {
        c.is_whitespace()
            || matches!(c, '\u{2800}'..='\u{28ff}' | '\u{25cb}'..='\u{25d3}' | '\u{2722}'..='\u{273d}' | '\u{00b7}' | '\u{2219}' | '*')
    };
    let t = t.trim_start_matches(spinner).trim_end();
    (!t.is_empty()).then(|| t.to_string())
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

/// `None` when any required part is missing; `panes`/`splits` must be present.
fn layout_of(v: &Value) -> Option<TabLayout> {
    let panes = v
        .get("panes")?
        .as_array()?
        .iter()
        .map(|p| {
            Some(LayoutPane {
                pane_id: str_of(p, "pane_id")?,
                rect: p.get("rect").and_then(rect_of)?,
                focused: bool_of(p, "focused"),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let splits = v
        .get("splits")?
        .as_array()?
        .iter()
        .map(|s| {
            Some(LayoutSplit {
                id: str_of(s, "id")?,
                direction: match s.get("direction")?.as_str()? {
                    "right" => SplitDirection::Right,
                    "down" => SplitDirection::Down,
                    _ => return None,
                },
                ratio: s.get("ratio")?.as_f64()? as f32,
                rect: s.get("rect").and_then(rect_of)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(TabLayout {
        tab_id: str_of(v, "tab_id")?,
        workspace_id: str_of(v, "workspace_id").unwrap_or_default(),
        area: v.get("area").and_then(rect_of)?,
        panes,
        splits,
        zoomed: bool_of(v, "zoomed"),
    })
}

fn seq_of(v: &Value) -> Option<u64> {
    v.get("state_change_seq").and_then(Value::as_u64)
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
                let title = agent_title(agent_row.and_then(|a| str_of(a, "terminal_title_stripped")));
                Ok(Pane {
                    tab_id: req_str(p, "tab_id", "pane")?,
                    workspace_id: req_str(p, "workspace_id", "pane")?,
                    agent,
                    agent_status: agent_row.map_or_else(|| status_of(p), status_of),
                    title,
                    label: str_of(p, "label").filter(|l| !l.is_empty()),
                    focused: bool_of(p, "focused"),
                    cwd: str_of(p, "cwd"),
                    state_change_seq: agent_row.and_then(seq_of).unwrap_or(0),
                    id,
                })
            })
            .collect::<Result<Vec<_>, HerdrError>>()?;

        let focused_tab_id = str_of(snapshot, "focused_tab_id");
        let focused_layout = array(snapshot, "layouts")
            .iter()
            .find(|l| focused_tab_id.is_some() && str_of(l, "tab_id") == focused_tab_id);
        let layout_area = focused_layout.and_then(|l| l.get("area")).and_then(rect_of);
        let layout = focused_layout.and_then(layout_of);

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
            layout,
        })
    }

    pub fn apply(&mut self, ev: &EventEnvelope) -> Applied {
        let d = &ev.data;
        match ev.event.as_str() {
            // herdr 0.8 replays its recent event history to every new subscriber,
            // so a focus event may be old. Focus comes only from the snapshot.
            "workspace_focused" | "tab_focused" | "pane_focused" => Applied::NeedsResync,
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
                        pane.title = agent_title(Some(t));
                    }
                }
                // Present (string or null) only when herdr sends the whole pane.
                if pv.get("label").is_some() {
                    pane.label = str_of(pv, "label").filter(|l| !l.is_empty());
                }
                if let Some(c) = str_of(pv, "cwd") {
                    pane.cwd = Some(c);
                }
                // herdr 0.8 does not send it here; the snapshot refreshes it on resync.
                if let Some(seq) = seq_of(pv) {
                    pane.state_change_seq = seq;
                }
                // A focus change may be replayed history: the snapshot decides.
                match pv.get("focused").and_then(Value::as_bool) {
                    Some(f) if f != pane.focused => Applied::NeedsResync,
                    _ => Applied::Updated,
                }
            }
            "layout_updated" => {
                let Some(l) = d.get("layout") else { return Applied::Ignored };
                let tab = str_of(l, "tab_id");
                if tab.is_none() || tab != self.focused_tab_id {
                    return Applied::Ignored;
                }
                if !LAYOUT_EVENT_HAS_PANES {
                    return Applied::NeedsResync;
                }
                let Some(layout) = layout_of(l) else { return Applied::NeedsResync };
                // A pane this view does not know means the view (or the event) is stale.
                if layout.panes.iter().any(|lp| !self.panes.iter().any(|p| p.id == lp.pane_id)) {
                    return Applied::NeedsResync;
                }
                self.layout_area = Some(layout.area);
                self.layout = Some(layout);
                Applied::Updated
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
        let v = SessionView::from_snapshot("hs-large", &fixture("snapshot_large.json")).unwrap();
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
    fn spinner_frames_in_agent_title_are_not_a_change() {
        let mut v = small();
        let title = |t: &str| {
            env(
                "pane_updated",
                json!({"pane": {"pane_id": PANE, "agent": "claude", "terminal_title_stripped": t, "agent_status": "working"}}),
            )
        };
        v.apply(&title("\u{25d0} Fix tests"));
        let before = v.clone();
        for t in ["\u{25d1} Fix tests", "\u{25d3}  Fix tests", "\u{280b} Fix tests", "\u{2733} Fix tests", "Fix tests"] {
            v.apply(&title(t));
            assert_eq!(v, before, "title frame {t:?} changed the view");
        }
        assert_eq!(v.panes[0].title.as_deref(), Some("Fix tests"));
        v.apply(&title("\u{25d0} \u{2733}"));
        assert_eq!(v.panes[0].title, None, "a title of only glyphs is no title");
    }

    #[test]
    fn pane_label_from_snapshot_and_update() {
        let mut snap = fixture("snapshot_small.json");
        snap["panes"][0]["label"] = json!("build");
        let mut v = SessionView::from_snapshot("hs-small", &snap).unwrap();
        assert_eq!(v.panes[0].label.as_deref(), Some("build"));
        // No label key: unchanged.
        v.apply(&env("pane_updated", json!({"pane": {"pane_id": PANE, "agent_status": "idle"}})));
        assert_eq!(v.panes[0].label.as_deref(), Some("build"));
        // Reset to null: cleared.
        v.apply(&env("pane_updated", json!({"pane": {"pane_id": PANE, "label": null}})));
        assert_eq!(v.panes[0].label, None);
        assert_eq!(small().panes[0].label, None);
    }

    #[test]
    fn pane_updated_unknown_pane_resyncs() {
        let mut v = small();
        let ev = env("pane_updated", json!({"pane": {"pane_id": "w9:p9", "agent_status": "idle"}}));
        assert!(matches!(v.apply(&ev), Applied::NeedsResync));
    }

    /// herdr replays old focus events to a new subscriber; focus comes only from snapshots.
    #[test]
    fn focus_events_leave_focus_to_the_snapshot() {
        let mut v = small();
        let before = v.clone();
        for ev in [
            env("workspace_focused", json!({"workspace_id": "w7"})),
            env("tab_focused", json!({"tab_id": "w7:t1", "workspace_id": "w7"})),
            env("pane_focused", json!({"pane_id": "w7:p1", "workspace_id": "w7"})),
        ] {
            assert_eq!(v.apply(&ev), Applied::NeedsResync, "{}", ev.event);
        }
        assert_eq!(v, before);
        assert_eq!(v.focused_workspace_id.as_deref(), Some(WS));
        assert_eq!(v.focused_tab_id.as_deref(), Some(TAB));
        assert_eq!(v.focused_pane_id.as_deref(), Some(PANE));
    }

    #[test]
    fn pane_updated_focus_change_resyncs_without_moving_focus() {
        let mut v = small();
        let mut extra = v.panes[0].clone();
        extra.id = "w1:p2".into();
        extra.focused = false;
        v.panes.push(extra);
        let ev = env("pane_updated", json!({"pane": {"pane_id": "w1:p2", "focused": true, "cwd": "/tmp/q"}}));
        assert_eq!(v.apply(&ev), Applied::NeedsResync);
        assert!(v.panes[0].focused && !v.panes[1].focused);
        assert_eq!(v.focused_pane_id.as_deref(), Some(PANE));
        assert_eq!(v.panes[1].cwd.as_deref(), Some("/tmp/q"), "other fields still apply");
        // Focus as the view already has it: a plain update.
        let ev = env("pane_updated", json!({"pane": {"pane_id": PANE, "focused": true, "cwd": "/tmp/r"}}));
        assert_eq!(v.apply(&ev), Applied::Updated);
        let ev = env("pane_updated", json!({"pane": {"pane_id": "w1:p2", "focused": false}}));
        assert_eq!(v.apply(&ev), Applied::Updated);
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
        let v = SessionView::from_snapshot("hs-large", &fixture("snapshot_large.json")).unwrap();
        let text = serde_json::to_string_pretty(&v).unwrap() + "\n";
        let path = format!("{}/../src/lib/fixtures/view_large.json", env!("CARGO_MANIFEST_DIR"));
        if std::env::var("UPDATE_VIEW_FIXTURE").is_ok() {
            std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "run with UPDATE_VIEW_FIXTURE=1");
        assert!(text.contains("\"focusedWorkspaceId\""));
    }

    #[test]
    fn layout_from_snapshot_and_event() {
        let mut v = small();
        assert!(v.layout.as_ref().is_some_and(|l| !l.panes.is_empty()));
        assert_eq!(v.layout.as_ref().map(|l| l.area), v.layout_area);
        let tab = v.focused_tab_id.clone().unwrap();
        let ev = env(
            "layout_updated",
            json!({"layout": {"tab_id": tab, "workspace_id": WS, "zoomed": false, "focused_pane_id": PANE,
                "area": {"x":36,"y":1,"width":100,"height":40},
                "panes": [{"pane_id": PANE, "focused": true, "rect": {"x":36,"y":1,"width":50,"height":40}}],
                "splits": [{"id":"s1","direction":"right","ratio":0.5,"rect":{"x":36,"y":1,"width":100,"height":40}}]}}),
        );
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.layout_area, Some(Rect { x: 36, y: 1, width: 100, height: 40 }));
        let l = v.layout.unwrap();
        assert_eq!(l.panes[0].rect.width, 50);
        assert_eq!(l.splits[0].direction, SplitDirection::Right);
        assert_eq!(l.splits[0].ratio, 0.5);
    }

    #[test]
    fn layout_updated_without_panes_resyncs() {
        let mut v = small();
        let tab = v.focused_tab_id.clone().unwrap();
        let ev = env("layout_updated", json!({"layout": {"tab_id": tab, "area": {"x":1,"y":1,"width":2,"height":3}}}));
        assert!(matches!(v.apply(&ev), Applied::NeedsResync));
    }

    #[test]
    fn layout_serializes_camel_case() {
        let v = serde_json::to_value(small()).unwrap();
        let l = &v["layout"];
        assert_eq!(l["tabId"], TAB);
        assert_eq!(l["workspaceId"], WS);
        assert_eq!(l["panes"][0]["paneId"], PANE);
        assert_eq!(l["zoomed"], false);
        let split = serde_json::to_value(LayoutSplit {
            id: "s".into(),
            direction: SplitDirection::Down,
            ratio: 0.25,
            rect: Rect { x: 0, y: 0, width: 1, height: 1 },
        })
        .unwrap();
        assert_eq!(split["direction"], "down");
    }

    #[test]
    fn state_change_seq_read_from_agents() {
        let mut snap = fixture("snapshot_small.json");
        let snap = snap.get_mut("result").and_then(|r| r.get_mut("snapshot")).map(|s| s.take()).unwrap_or(snap);
        let mut snap = snap;
        snap["agents"] = json!([{"pane_id": PANE, "agent": "claude", "agent_status": "done", "state_change_seq": 7}]);
        let mut v = SessionView::from_snapshot("hs-small", &snap).unwrap();
        assert_eq!(v.panes[0].state_change_seq, 7);
        assert_eq!(small().panes[0].state_change_seq, 0);
        let ev = env("pane_updated", json!({"pane": {"pane_id": PANE, "state_change_seq": 9}}));
        assert!(matches!(v.apply(&ev), Applied::Updated));
        assert_eq!(v.panes[0].state_change_seq, 9);
        let ev = env("pane_updated", json!({"pane": {"pane_id": PANE, "agent_status": "idle"}}));
        v.apply(&ev);
        assert_eq!(v.panes[0].state_change_seq, 9);
    }

    #[test]
    fn layout_updated_with_unknown_pane_resyncs() {
        let mut v = small();
        let tab = v.focused_tab_id.clone().unwrap();
        let ev = env(
            "layout_updated",
            json!({"layout": {"tab_id": tab, "workspace_id": WS, "zoomed": false, "focused_pane_id": "w1:p9",
                "area": {"x":36,"y":1,"width":100,"height":40},
                "panes": [{"pane_id": "w1:p9", "focused": true, "rect": {"x":36,"y":1,"width":50,"height":40}}],
                "splits": []}}),
        );
        assert!(matches!(v.apply(&ev), Applied::NeedsResync));
    }
}
