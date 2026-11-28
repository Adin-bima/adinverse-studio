//! Approval entries (persisted in `teams.json`) and one-time grants (memory only).

use serde::{Deserialize, Serialize};

pub const GRANT_TTL_MS: u64 = 600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalKind {
    Action,
    Decision,
    MakefileChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalEntry {
    pub id: String,
    pub session: String,
    pub team: String,
    pub pane: String,
    pub persona: String,
    pub kind: ApprovalKind,
    pub target: Option<String>,
    pub args: Vec<String>,
    pub summary: String,
    pub item: Option<String>,
    pub created_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub id: String,
    pub session: String,
    pub team: String,
    pub pane: String,
    pub target: String,
    pub args: Vec<String>,
    pub by_user: bool,
    pub expires_ms: u64,
}

#[derive(Debug, Default)]
pub struct GrantBook {
    grants: Vec<Grant>,
}

impl GrantBook {
    pub fn issue(&mut self, g: Grant) {
        self.grants.push(g);
    }

    /// Removes and returns the matching grant. Expired grants are dropped on the way.
    pub fn consume(
        &mut self,
        session: &str,
        pane: &str,
        target: &str,
        args: &[String],
        now: u64,
    ) -> Result<Grant, String> {
        self.grants.retain(|g| g.expires_ms > now);
        let pos = self
            .grants
            .iter()
            .position(|g| g.session == session && g.pane == pane && g.target == target && g.args == args);
        match pos {
            Some(i) => Ok(self.grants.remove(i)),
            None => Err(format!(
                "Tidak ada approval untuk {target} dengan argumen ini; panggil request_approval dulu"
            )),
        }
    }

    pub fn revoke_team(&mut self, session: &str, team: &str) -> usize {
        let n = self.grants.len();
        self.grants.retain(|g| !(g.session == session && g.team == team));
        n - self.grants.len()
    }

    pub fn revoke_pane(&mut self, session: &str, pane: &str) -> usize {
        let n = self.grants.len();
        self.grants.retain(|g| !(g.session == session && g.pane == pane));
        n - self.grants.len()
    }
}

pub fn approval_id(n: u64) -> String {
    format!("ap{n}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(team: &str, pane: &str, args: &[&str], expires: u64) -> Grant {
        Grant {
            id: "ap1".into(),
            session: "s".into(),
            team: team.into(),
            pane: pane.into(),
            target: "push".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            by_user: true,
            expires_ms: expires,
        }
    }

    fn a(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn grant_is_single_use_and_bound() {
        let mut b = GrantBook::default();
        b.issue(grant("t1", "p1", &["BRANCH=fe-1"], GRANT_TTL_MS));
        assert!(b.consume("s", "p1", "push", &a(&["BRANCH=main"]), 1).is_err());
        assert!(b.consume("s", "p2", "push", &a(&["BRANCH=fe-1"]), 1).is_err());
        assert!(b.consume("s", "p1", "push", &a(&["BRANCH=fe-1"]), 1).is_ok());
        let e = b.consume("s", "p1", "push", &a(&["BRANCH=fe-1"]), 1).unwrap_err();
        assert_eq!(e, "Tidak ada approval untuk push dengan argumen ini; panggil request_approval dulu");
        b.issue(grant("t1", "p1", &[], 100));
        assert!(b.consume("s", "p1", "push", &[], 100).is_err());
        b.issue(grant("t1", "p1", &[], GRANT_TTL_MS));
        b.issue(grant("t2", "p3", &[], GRANT_TTL_MS));
        assert_eq!(b.revoke_team("s", "t1"), 1);
        assert!(b.consume("s", "p3", "push", &[], 1).is_ok());
        b.issue(grant("t2", "p3", &[], GRANT_TTL_MS));
        assert_eq!(b.revoke_pane("s", "p3"), 1);
        assert_eq!(approval_id(4), "ap4");
    }
}
