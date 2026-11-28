use crate::studio::personas::Role;
use crate::team::auto::approvals::ApprovalEntry;
use crate::team::auto::policy::AutoPolicy;
use crate::team::auto::scope::AutoRun;
use serde::{Deserialize, Serialize};

pub const TEAMS_FILE: &str = "teams.json";
pub const EV_TEAMS: &str = "teams-changed";
pub const EV_TEAM_MESSAGE: &str = "team-message";
pub const AUTO_RETIRE_MS: u64 = 30 * 60_000;
pub const MAX_MESSAGE_CHARS: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TeamKind {
    Bebas,
    Epic,
    Bugfix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TeamMode {
    #[default]
    Manual,
    FullAuto,
}

impl<'de> Deserialize<'de> for TeamMode {
    // Mode yang belum dikenal (mis. dari versi lebih baru) dibaca sebagai manual.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "fullAuto" => TeamMode::FullAuto,
            _ => TeamMode::Manual,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemberState {
    Starting,
    Working,
    Review,
    Revision,
    Failed,
    Retired,
}

impl MemberState {
    pub fn label(&self) -> &'static str {
        match self {
            MemberState::Starting => "mulai",
            MemberState::Working => "kerja",
            MemberState::Review => "review",
            MemberState::Revision => "revisi",
            MemberState::Failed => "gagal",
            MemberState::Retired => "pensiun",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub pane: String,
    pub workspace_id: String,
    pub persona: String,
    pub role: Role,
    pub field: Option<String>,
    pub parent: Option<String>,
    pub task_id: Option<String>,
    pub title: Option<String>,
    pub cwd: String,
    pub branch: Option<String>,
    pub state: MemberState,
    pub lease_ids: Vec<String>,
    pub created_ms: u64,
    pub reported_ms: Option<u64>,
    pub report_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_task: Option<String>,
    /// Summary file a retired senior left; the next senior of the same persona reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub name: String,
    pub kind: TeamKind,
    pub mode: TeamMode,
    pub session: String,
    pub workspace_id: String,
    pub cwd: String,
    pub repo: Option<String>,
    pub config_dir: Option<String>,
    pub results_dir: String,
    pub created_ms: u64,
    pub next_task: u32,
    pub closed: bool,
    pub members: Vec<Member>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub auto: Option<AutoRun>,
    /// Policy snapshot taken at creation in every mode, so a Manual team is held to the same
    /// Makefile and patterns as a full-auto one even when `STUDIO.md` changes later.
    #[serde(default)]
    pub policy: Option<AutoPolicy>,
    #[serde(default)]
    pub approvals: Vec<ApprovalEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamsFile {
    pub version: u32,
    pub teams: Vec<Team>,
    /// `YYYY-MM-DD` of the last daily digest.
    #[serde(default)]
    pub digest_day: Option<String>,
}

impl Default for TeamsFile {
    fn default() -> Self {
        Self { version: 1, teams: Vec::new(), digest_day: None }
    }
}

impl Team {
    /// The policy snapshot in force: the full-auto run's, else the one taken at creation.
    pub fn effective_policy(&self) -> Option<&AutoPolicy> {
        match &self.auto {
            Some(a) if !a.policy.makefile.is_empty() => Some(&a.policy),
            _ => self.policy.as_ref(),
        }
    }

    pub fn effective_policy_mut(&mut self) -> Option<&mut AutoPolicy> {
        match &mut self.auto {
            Some(a) if !a.policy.makefile.is_empty() => Some(&mut a.policy),
            _ => self.policy.as_mut(),
        }
    }
}

impl TeamsFile {
    pub fn live(&self) -> impl Iterator<Item = &Team> {
        self.teams.iter().filter(|t| !t.closed)
    }

    pub fn live_count(&self) -> usize {
        self.live().count()
    }

    pub fn member(&self, session: &str, pane: &str) -> Option<(&Team, &Member)> {
        self.live()
            .filter(|t| t.session == session)
            .find_map(|t| {
                t.members
                    .iter()
                    .find(|m| m.pane == pane && m.state != MemberState::Retired)
                    .map(|m| (t, m))
            })
    }

    pub fn member_mut(&mut self, session: &str, pane: &str) -> Option<(&mut Team, usize)> {
        self.teams
            .iter_mut()
            .filter(|t| !t.closed && t.session == session)
            .find_map(|t| {
                let i = t
                    .members
                    .iter()
                    .position(|m| m.pane == pane && m.state != MemberState::Retired)?;
                Some((t, i))
            })
    }

    pub fn live_assistants(&self, repo: Option<&str>, field: &str) -> usize {
        self.live()
            .filter(|t| t.repo.as_deref() == repo)
            .flat_map(|t| t.members.iter())
            .filter(|m| {
                m.role == Role::Assistant
                    && m.field.as_deref() == Some(field)
                    && matches!(
                        m.state,
                        MemberState::Starting
                            | MemberState::Working
                            | MemberState::Review
                            | MemberState::Revision
                    )
            })
            .count()
    }
}

pub fn sanitize_key(key: &str) -> Result<String, String> {
    let s: String = key
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c == ' ' || c == '_' { '-' } else { c })
        .collect();
    if s.is_empty() {
        return Err("Kunci epic wajib diisi".into());
    }
    if !s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("Kunci epic hanya huruf, angka, '-'".into());
    }
    if s.chars().count() > 32 {
        return Err("Kunci epic maksimal 32 karakter".into());
    }
    Ok(s)
}

pub fn team_name(kind: TeamKind, key: Option<&str>, taken: &[&str]) -> Result<String, String> {
    match kind {
        TeamKind::Epic => {
            let name = format!("epic-{}", sanitize_key(key.unwrap_or(""))?);
            if taken.contains(&name.as_str()) {
                return Err(format!("Tim {name} sudah ada"));
            }
            Ok(name)
        }
        TeamKind::Bugfix => numbered("bugfix", taken),
        TeamKind::Bebas => match key.map(str::trim).filter(|k| !k.is_empty()) {
            Some(k) => {
                let name = sanitize_key(k).map_err(|e| e.replacen("Kunci epic", "Nama tim", 1))?;
                if taken.contains(&name.as_str()) {
                    return Err(format!("Tim {name} sudah ada"));
                }
                Ok(name)
            }
            None => numbered("tim", taken),
        },
    }
}

/// `base`, then `base-2`, `base-3`, … — the first one not in `taken`.
fn numbered(base: &str, taken: &[&str]) -> Result<String, String> {
    if !taken.contains(&base) {
        return Ok(base.into());
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|n| !taken.contains(&n.as_str()))
        .ok_or_else(|| format!("Nama tim {base} habis"))
}

pub fn task_id(field: &str, n: u32) -> String {
    format!("{field}-{n}")
}

pub fn envelope(from: &str, persona: &str, task: Option<&str>, body: &str) -> String {
    format!(
        "[studio from={from} persona={persona} task={}] {body}",
        task.unwrap_or("-")
    )
}

/// Short label of a task message: first non-empty line of `body`, trimmed, cut at 60
/// characters (plus `…`); prefixed with `<task> · ` when there is a task id.
pub fn task_label(task: Option<&str>, body: &str) -> String {
    const MAX: usize = 60;
    let line = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = if line.chars().count() > MAX {
        format!("{}…", line.chars().take(MAX).collect::<String>())
    } else {
        line.to_string()
    };
    match task {
        Some(t) => format!("{t} · {line}"),
        None => line,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamMessageEvent {
    pub session: String,
    pub team: String,
    pub from: String,
    pub to: String,
    pub direction: String,
    pub task: Option<String>,
    pub at_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(pane: &str, field: &str, state: MemberState) -> Member {
        Member {
            pane: pane.into(),
            workspace_id: "w1".into(),
            persona: format!("{field}-assistant"),
            role: Role::Assistant,
            field: Some(field.into()),
            parent: None,
            task_id: None,
            title: None,
            cwd: "/tmp/x".into(),
            branch: None,
            state,
            lease_ids: vec![],
            created_ms: 0,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        }
    }

    fn team(name: &str, repo: &str, closed: bool, members: Vec<Member>) -> Team {
        Team {
            name: name.into(),
            kind: TeamKind::Epic,
            mode: TeamMode::Manual,
            session: "s1".into(),
            workspace_id: "w1".into(),
            cwd: "/tmp/x".into(),
            repo: Some(repo.into()),
            config_dir: None,
            results_dir: "/tmp/r".into(),
            created_ms: 0,
            next_task: 1,
            closed,
            members,
            paused: false,
            policy: None,
            auto: None,
            approvals: Vec::new(),
        }
    }

    #[test]
    fn names() {
        assert_eq!(team_name(TeamKind::Epic, Some("Toko Baru"), &[]).unwrap(), "epic-toko-baru");
        assert_eq!(
            team_name(TeamKind::Epic, Some(""), &[]).unwrap_err(),
            "Kunci epic wajib diisi"
        );
        assert_eq!(
            team_name(TeamKind::Epic, Some("a/b"), &[]).unwrap_err(),
            "Kunci epic hanya huruf, angka, '-'"
        );
        assert_eq!(team_name(TeamKind::Bugfix, None, &["bugfix"]).unwrap(), "bugfix-2");
        assert_eq!(team_name(TeamKind::Bugfix, None, &[]).unwrap(), "bugfix");
        assert_eq!(
            team_name(TeamKind::Bugfix, None, &["bugfix", "bugfix-2"]).unwrap(),
            "bugfix-3"
        );
        assert_eq!(
            team_name(TeamKind::Epic, Some("toko"), &["epic-toko"]).unwrap_err(),
            "Tim epic-toko sudah ada"
        );
        assert_eq!(team_name(TeamKind::Bebas, None, &[]).unwrap(), "tim");
        assert_eq!(team_name(TeamKind::Bebas, Some("  "), &["tim"]).unwrap(), "tim-2");
        assert_eq!(team_name(TeamKind::Bebas, None, &["tim", "tim-2"]).unwrap(), "tim-3");
        assert_eq!(team_name(TeamKind::Bebas, Some("Proyek Saya"), &[]).unwrap(), "proyek-saya");
        assert_eq!(team_name(TeamKind::Bebas, Some("a/b"), &[]).unwrap_err(), "Nama tim hanya huruf, angka, '-'");
        assert_eq!(team_name(TeamKind::Bebas, Some("riset"), &["riset"]).unwrap_err(), "Tim riset sudah ada");
        assert_eq!(serde_json::to_string(&TeamKind::Bebas).unwrap(), "\"bebas\"");
        assert_eq!(serde_json::from_str::<TeamKind>("\"bugfix\"").unwrap(), TeamKind::Bugfix);
        assert_eq!(task_id("fe", 3), "fe-3");
    }

    #[test]
    fn envelope_format() {
        assert_eq!(
            envelope("w1:p2", "senior-fe", Some("fe-3"), "cek ini"),
            "[studio from=w1:p2 persona=senior-fe task=fe-3] cek ini"
        );
        assert_eq!(
            envelope("w1:p2", "senior-fe", None, "cek ini"),
            "[studio from=w1:p2 persona=senior-fe task=-] cek ini"
        );
    }

    #[test]
    fn labels() {
        assert_eq!(MemberState::Starting.label(), "mulai");
        assert_eq!(MemberState::Working.label(), "kerja");
        assert_eq!(MemberState::Review.label(), "review");
        assert_eq!(MemberState::Revision.label(), "revisi");
        assert_eq!(MemberState::Failed.label(), "gagal");
        assert_eq!(MemberState::Retired.label(), "pensiun");
    }

    #[test]
    fn member_lookup_skips_retired_and_closed() {
        let f = TeamsFile {
            version: 1,
            teams: vec![
                team(
                    "a",
                    "A",
                    false,
                    vec![
                        member("p1", "fe", MemberState::Working),
                        member("p2", "fe", MemberState::Retired),
                    ],
                ),
                team("b", "A", true, vec![member("p3", "fe", MemberState::Working)]),
            ],
            digest_day: None,
        };
        assert_eq!(f.member("s1", "p1").unwrap().1.pane, "p1");
        assert!(f.member("s1", "p2").is_none());
        assert!(f.member("s1", "p3").is_none());
        assert!(f.member("other", "p1").is_none());
        assert_eq!(f.live_count(), 1);
        let mut f = f;
        let (t, i) = f.member_mut("s1", "p1").unwrap();
        assert_eq!((t.name.as_str(), i), ("a", 0));
        assert!(f.member_mut("s1", "p2").is_none());
        assert!(f.member_mut("s1", "p3").is_none());
    }

    #[test]
    fn live_assistants_counts_per_repo_and_field() {
        let f = TeamsFile {
            version: 1,
            teams: vec![
                team(
                    "a",
                    "A",
                    false,
                    vec![
                        member("p1", "fe", MemberState::Working),
                        member("p2", "fe", MemberState::Review),
                        member("p3", "fe", MemberState::Failed),
                    ],
                ),
                team("b", "B", false, vec![member("p4", "fe", MemberState::Working)]),
            ],
            digest_day: None,
        };
        assert_eq!(f.live_assistants(Some("A"), "fe"), 2);
        assert_eq!(f.live_assistants(Some("B"), "fe"), 1);
        assert_eq!(f.live_assistants(Some("A"), "be"), 0);
    }

    #[test]
    fn unknown_mode_reads_as_manual() {
        let json = serde_json::json!({
            "name": "epic-toko", "kind": "epic", "mode": "turbo", "session": "s1",
            "workspaceId": "w1", "cwd": "/tmp/x", "repo": null, "configDir": null,
            "resultsDir": "/tmp/r", "createdMs": 5, "nextTask": 2, "closed": false,
            "members": []
        });
        let t: Team = serde_json::from_value(json).unwrap();
        assert_eq!(t.mode, TeamMode::Manual);
        assert_eq!(t.name, "epic-toko");
        assert_eq!(t.next_task, 2);
        assert!(!t.paused && t.auto.is_none() && t.approvals.is_empty());
    }

    #[test]
    fn full_auto_roundtrip() {
        use crate::team::auto::approvals::ApprovalKind;
        use crate::team::auto::policy::AutoPolicy;
        use crate::team::auto::scope::{ItemState, ScopeItem, ScopeKind};
        let mut t = team("epic-toko", "A", false, vec![]);
        t.mode = TeamMode::FullAuto;
        t.paused = true;
        t.auto = Some(AutoRun {
            scope: ScopeKind::Plans,
            source: "a.md\nb.md".into(),
            items: vec![ScopeItem {
                id: "plan-1".into(),
                title: "a.md".into(),
                state: ItemState::NungguQa,
                note: None,
                commit: Some("abc".into()),
                pr: None,
                qa: None,
                updated_ms: 7,
            }],
            items_set: true,
            qa_check_min: 30,
            last_qa_check_ms: 9,
            finished: false,
            policy: AutoPolicy { allow: vec!["push".into()], ..Default::default() },
        });
        t.approvals.push(ApprovalEntry {
            id: "ap1".into(),
            session: "s1".into(),
            team: "epic-toko".into(),
            pane: "p1".into(),
            persona: "senior-fe".into(),
            kind: ApprovalKind::Action,
            target: Some("push".into()),
            args: vec!["BRANCH=fe-1".into()],
            summary: "dorong".into(),
            item: None,
            created_ms: 3,
        });
        let text = serde_json::to_string(&t).unwrap();
        assert!(text.contains("\"mode\":\"fullAuto\"") && text.contains("nunggu_qa"), "{text}");
        let back: Team = serde_json::from_str(&text).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn task_label_cuts_first_line() {
        assert_eq!(task_label(Some("fe-1"), "\n  kerjakan form validasi\nbaris dua"), "fe-1 · kerjakan form validasi");
        assert_eq!(task_label(None, "\n  kerjakan form validasi\nbaris dua"), "kerjakan form validasi");
        let long = "a".repeat(70);
        assert_eq!(task_label(None, &long), format!("{}…", "a".repeat(60)));
        assert_eq!(task_label(None, &"a".repeat(60)), "a".repeat(60));
    }

    #[test]
    fn old_teams_json_reads() {
        let json = serde_json::json!({
            "pane": "w1:p2", "workspaceId": "w1", "persona": "senior-fe", "role": "senior",
            "field": null, "parent": null, "taskId": null, "title": null, "cwd": "/tmp/x",
            "branch": null, "state": "working", "leaseIds": [], "createdMs": 0,
            "reportedMs": null, "reportPath": null
        });
        let m: Member = serde_json::from_value(json).unwrap();
        assert_eq!(m.current_task, None);
        assert!(serde_json::to_value(&m).unwrap().get("currentTask").is_none());
    }
}
