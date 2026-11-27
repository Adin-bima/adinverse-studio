//! Team operations an agent asks for through the MCP tools. The caller is always the pane
//! the request came from (`holder`), never an argument.

use super::launch::{ensure_installed, new_pane_id, start_persona};
use super::model::*;
use super::service::TeamService;
use crate::control::ReplySink;
use crate::gate::lease::LeaseHolder;
use crate::studio::personas::{Role, persona};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TeamOp {
    SpawnSenior { persona: String },
}

impl TeamService {
    /// Runs `op` for the team member `holder`. Not a live member: refused.
    pub async fn handle(self: &Arc<Self>, holder: LeaseHolder, op: TeamOp, _out: &ReplySink) -> Result<Value, String> {
        if self.caller(&holder).is_none() {
            return Err("pane ini bukan anggota tim Studio".into());
        }
        match op {
            TeamOp::SpawnSenior { persona } => self.spawn_senior(&holder, &persona).await,
        }
    }

    /// Adds a senior to the caller's team: a new pane under the last senior (or beside the
    /// orchestrator), started like in `create_team`. Orchestrator only.
    async fn spawn_senior(self: &Arc<Self>, holder: &LeaseHolder, persona_id: &str) -> Result<Value, String> {
        let _one_at_a_time = self.create_lock.lock().await;
        let (team, caller) = {
            let f = self.lock();
            let (t, m) = f.member(&holder.session, &holder.pane).ok_or("pane ini bukan anggota tim Studio")?;
            (t.clone(), m.clone())
        };
        if caller.role != Role::Orchestrator {
            return Err("Hanya orchestrator yang boleh membuat senior".into());
        }
        let def = persona(persona_id).filter(|p| p.role == Role::Senior).ok_or_else(|| format!("Persona {persona_id} bukan senior"))?;
        if !self.studio.get().persona_on(def.id) {
            return Err(format!("{} dimatikan di Pengaturan", def.label));
        }
        let live_senior = |m: &&Member| m.role == Role::Senior && !matches!(m.state, MemberState::Retired | MemberState::Failed);
        if team.members.iter().filter(live_senior).any(|m| m.persona == def.id) {
            return Err(format!("{} sudah ada di tim ini", def.label));
        }
        let install_dir = team.config_dir.as_deref().map(std::path::PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".claude")));
        if let Some(dir) = &install_dir {
            ensure_installed(dir, def.id)?;
        }
        let seniors: Vec<&Member> = team.members.iter().filter(live_senior).collect();
        let (target, direction) = match seniors.last() {
            Some(m) => (m.pane.clone(), "down"),
            None => (caller.pane.clone(), "right"),
        };
        let session = team.session.as_str();
        let mut params = json!({ "target_pane_id": target, "direction": direction });
        if let Some(d) = &team.config_dir {
            params["env"] = json!({ "CLAUDE_CONFIG_DIR": d });
        }
        let pane = self
            .api
            .call(session, "pane.split", params)
            .await
            .and_then(|v| new_pane_id(&v))
            .map_err(|e| format!("Gagal membagi pane tim: {e}"))?;
        let member = Member {
            pane: pane.clone(),
            workspace_id: team.workspace_id.clone(),
            persona: def.id.to_string(),
            role: Role::Senior,
            field: def.field.map(str::to_string),
            parent: None,
            task_id: None,
            title: None,
            cwd: team.cwd.clone(),
            branch: None,
            state: MemberState::Starting,
            lease_ids: Vec::new(),
            created_ms: (self.clock)(),
            reported_ms: None,
            report_path: None,
        };
        let name = team.name.clone();
        self.mutate(|f| {
            if let Some(t) = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name) {
                t.members.push(member);
            }
        })?;
        let kind_word = match team.kind {
            TeamKind::Epic => "epic",
            TeamKind::Bugfix => "bugfix",
        };
        let prompt = envelope(
            "studio",
            "studio",
            None,
            &format!("Kamu {} tim {name} ({kind_word}). Panggil team_config() lalu tunggu tugas.", def.label),
        );
        let label = format!("{} · {name}", def.label);
        let started = start_persona(self.api.as_ref(), session, &pane, def.id, &label, &team.results_dir, None, &prompt).await;
        let state = if started.is_ok() { MemberState::Working } else { MemberState::Failed };
        self.mutate(|f| {
            if let Some((t, i)) = f.member_mut(session, &pane) {
                t.members[i].state = state;
            }
        })?;
        started.map_err(|e| format!("{} gagal dijalankan: {e}", def.label))?;
        Ok(json!({ "pane": pane, "persona": def.id }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ReplySink;
    use crate::gate::lease::LeaseHolder;
    use crate::team::model::MemberState;
    use crate::team::service::tests::{fx, req, set};
    use serde_json::json;

    fn holder(pane: &str) -> LeaseHolder {
        LeaseHolder { session: "kerja".into(), pane: pane.into() }
    }

    fn op(p: &str) -> TeamOp {
        TeamOp::SpawnSenior { persona: p.into() }
    }

    #[tokio::test]
    async fn spawn_senior_rules() {
        let f = fx();
        f.svc.create_team(req(&f, &["senior-fe"])).await.unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let e = f.svc.handle(holder("w1:p2"), op("senior-be"), &out).await.unwrap_err();
        assert!(e.contains("Hanya orchestrator yang boleh membuat senior"), "{e}");
        let e = f.svc.handle(holder("w9:p9"), op("senior-be"), &out).await.unwrap_err();
        assert!(e.contains("bukan anggota tim"), "{e}");
        let e = f.svc.handle(holder("w1:p1"), op("senior-fe"), &out).await.unwrap_err();
        assert!(e.contains("sudah ada"), "{e}");
        let e = f.svc.handle(holder("w1:p1"), op("fe-assistant"), &out).await.unwrap_err();
        assert_eq!(e, "Persona fe-assistant bukan senior");
        set(&f, |s| s.personas.get_mut("senior-be").unwrap().enabled = false);
        let e = f.svc.handle(holder("w1:p1"), op("senior-be"), &out).await.unwrap_err();
        assert!(e.contains("dimatikan di Pengaturan"), "{e}");
        set(&f, |s| s.personas.get_mut("senior-be").unwrap().enabled = true);
        f.api.calls.lock().unwrap().clear();
        let v = f.svc.handle(holder("w1:p1"), op("senior-be"), &out).await.unwrap();
        assert_eq!(v, json!({"pane": "w1:p3", "persona": "senior-be"}));
        let calls = f.api.calls.lock().unwrap().clone();
        assert_eq!(calls[0].1, "pane.split");
        assert_eq!(calls[0].2["target_pane_id"], "w1:p2");
        assert_eq!(calls[0].2["direction"], "down");
        let start = calls.iter().find(|c| c.1 == "agent.start").unwrap();
        assert_eq!(start.2["pane_id"], "w1:p3");
        assert!(start.2["args"].to_string().contains("studio-senior-be"), "{}", start.2);
        let team = &f.svc.view().teams[0];
        let m = team.members.iter().find(|m| m.pane == "w1:p3").unwrap();
        assert_eq!(m.persona, "senior-be");
        assert_eq!(m.state, MemberState::Working);
    }
}
