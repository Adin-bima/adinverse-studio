use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub session: Option<String>,
    pub workspace_id: Option<String>,
    pub tab_id: Option<String>,
    pub pane_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReminderState {
    Active,
    Done,
    /// A state written by a newer version: neither shown nor fired.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub at: DateTime<Local>,
    pub message: String,
    pub title: Option<String>,
    pub origin: Origin,
    pub created: DateTime<Local>,
    pub state: ReminderState,
    pub fired: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReminderFile {
    pub version: u32,
    pub reminders: Vec<Reminder>,
}

impl Default for ReminderFile {
    fn default() -> Self {
        Self { version: crate::datafile::FILE_VERSION, reminders: Vec::new() }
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
    String::from_utf8(out).unwrap()
}

pub fn new_id(now: DateTime<Local>, existing: &[Reminder]) -> String {
    let base = format!("r{}", base36(now.timestamp().max(0) as u64));
    let taken = |id: &str| existing.iter().any(|r| r.id == id);
    if !taken(&base) {
        return base;
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap()
}

pub fn add(file: &mut ReminderFile, r: Reminder) {
    file.reminders.push(r);
}

pub fn cancel(file: &mut ReminderFile, id: &str) -> bool {
    let before = file.reminders.len();
    file.reminders.retain(|r| r.id != id);
    file.reminders.len() != before
}

pub fn snooze(file: &mut ReminderFile, id: &str, until: DateTime<Local>) -> bool {
    match file.reminders.iter_mut().find(|r| r.id == id) {
        Some(r) => {
            r.at = until;
            r.fired = false;
            r.state = ReminderState::Active;
            true
        }
        None => false,
    }
}

pub fn complete(file: &mut ReminderFile, id: &str) -> bool {
    match file.reminders.iter_mut().find(|r| r.id == id) {
        Some(r) => {
            r.state = ReminderState::Done;
            true
        }
        None => false,
    }
}

pub fn active(file: &ReminderFile) -> Vec<&Reminder> {
    let mut v: Vec<&Reminder> = file
        .reminders
        .iter()
        .filter(|r| r.state == ReminderState::Active)
        .collect();
    v.sort_by_key(|r| r.at);
    v
}

pub fn due(file: &ReminderFile, now: DateTime<Local>) -> Vec<(String, bool)> {
    file.reminders
        .iter()
        .filter(|r| r.state == ReminderState::Active && !r.fired && r.at <= now)
        .map(|r| (r.id.clone(), now - r.at > Duration::seconds(60)))
        .collect()
}

pub fn origin_from_env(env: &HashMap<String, String>) -> Origin {
    let get = |k: &str| env.get(k).filter(|v| !v.is_empty()).cloned();
    Origin {
        session: get("HERDR_SESSION"),
        workspace_id: get("HERDR_WORKSPACE_ID"),
        tab_id: get("HERDR_TAB_ID"),
        pane_id: get("HERDR_PANE_ID"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDateTime, TimeZone};

    fn t(s: &str) -> DateTime<Local> {
        let f = if s.len() > 16 { "%Y-%m-%dT%H:%M:%S" } else { "%Y-%m-%dT%H:%M" };
        Local
            .from_local_datetime(&NaiveDateTime::parse_from_str(s, f).unwrap())
            .unwrap()
    }

    fn rem(id: &str, at: &str) -> Reminder {
        Reminder {
            id: id.into(),
            at: t(at),
            message: "m".into(),
            title: None,
            origin: Origin::default(),
            created: t("2026-11-27T08:00"),
            state: ReminderState::Active,
            fired: false,
        }
    }

    fn file_with(r: Reminder) -> ReminderFile {
        let mut f = ReminderFile::default();
        add(&mut f, r);
        f
    }

    #[test]
    fn unknown_state_and_fields_are_tolerated() {
        let mut v = serde_json::to_value(rem("r1", "2026-11-27T09:00")).unwrap();
        v["state"] = serde_json::json!("archived");
        let f: ReminderFile =
            serde_json::from_value(serde_json::json!({"version": 7, "reminders": [v], "future": true})).unwrap();
        assert_eq!(f.reminders[0].state, ReminderState::Unknown);
        assert!(active(&f).is_empty());
        assert_eq!(serde_json::to_value(ReminderFile::default()).unwrap()["version"], 1);
    }

    #[test]
    fn due_and_missed() {
        let mut f = file_with(rem("a", "2026-11-27T09:00"));
        assert_eq!(due(&f, t("2026-11-27T09:00:30")), vec![("a".to_string(), false)]);
        assert_eq!(due(&f, t("2026-11-27T09:05")), vec![("a".to_string(), true)]);
        assert!(due(&f, t("2026-11-27T08:59")).is_empty());
        f.reminders[0].fired = true;
        assert!(due(&f, t("2026-11-27T09:05")).is_empty());
        f.reminders[0].fired = false;
        f.reminders[0].state = ReminderState::Done;
        assert!(due(&f, t("2026-11-27T09:05")).is_empty());
    }

    #[test]
    fn snooze_rearms() {
        let mut f = file_with(rem("a", "2026-11-27T09:00"));
        f.reminders[0].fired = true;
        assert!(snooze(&mut f, "a", t("2026-11-27T09:10")));
        assert!(!f.reminders[0].fired);
        assert_eq!(f.reminders[0].at, t("2026-11-27T09:10"));
        assert!(!snooze(&mut f, "zz", t("2026-11-27T09:10")));
    }

    #[test]
    fn ids_and_lifecycle() {
        let now = t("2026-11-27T09:00");
        let id1 = new_id(now, &[]);
        assert!(id1.starts_with('r'));
        let r1 = rem(&id1, "2026-11-27T09:00");
        let id2 = new_id(now, std::slice::from_ref(&r1));
        assert_eq!(id2, format!("{id1}-2"));
        let mut f = file_with(r1);
        add(&mut f, rem("b", "2026-11-27T08:30"));
        assert_eq!(active(&f)[0].id, "b");
        assert!(complete(&mut f, "b"));
        assert_eq!(active(&f).len(), 1);
        assert!(cancel(&mut f, &id1));
        assert!(!cancel(&mut f, &id1));
    }

    #[test]
    fn serde_camel_case_roundtrip() {
        let f = file_with(rem("a", "2026-11-27T09:00"));
        let s = serde_json::to_string(&f).unwrap();
        assert!(s.contains("\"workspaceId\"") && s.contains("\"paneId\""));
        assert!(s.contains("\"state\":\"active\""));
        assert_eq!(serde_json::from_str::<ReminderFile>(&s).unwrap(), f);
    }

    #[test]
    fn origin_env() {
        let env: HashMap<String, String> = [
            ("HERDR_SESSION", "s1"),
            ("HERDR_PANE_ID", "p1"),
            ("HERDR_WORKSPACE_ID", ""),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let o = origin_from_env(&env);
        assert_eq!(o.session.as_deref(), Some("s1"));
        assert_eq!(o.pane_id.as_deref(), Some("p1"));
        assert_eq!(o.workspace_id, None);
        assert_eq!(o.tab_id, None);
    }
}
