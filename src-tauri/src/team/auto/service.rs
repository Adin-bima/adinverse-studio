//! Mode changes, pause/resume and the `[auto]` pane label of a team.

use super::audit::{self, AuditLine};
use super::policy::{AutoPolicy, full_auto_blockers, take_policy};
use super::scope::{AutoRun, ScopeReq, allow_warnings, validate_scope};
use crate::studio::layer::{load_layer, repo_key};
use crate::studio::personas::persona;
use crate::team::model::*;
use crate::team::service::TeamService;
use serde::Serialize;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeResult {
    pub team: Team,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCheck {
    pub blockers: Vec<String>,
    pub targets: Vec<String>,
    pub suggested: Vec<String>,
    pub allow: Vec<String>,
}

const LABEL_SOURCE: &str = "adinverse-studio";

fn alive(m: &Member) -> bool {
    !matches!(m.state, MemberState::Retired | MemberState::Failed)
}

impl TeamService {
    pub(crate) fn guard_work(team: &Team) -> Result<(), String> {
        if team.paused {
            return Err(format!("Tim {} dijeda", team.name));
        }
        if team.auto.as_ref().is_some_and(|a| a.finished) {
            return Err(format!("Tim {} sudah selesai", team.name));
        }
        Ok(())
    }

    fn live_team(&self, session: &str, name: &str) -> Result<Team, String> {
        self.lock()
            .live()
            .find(|t| t.session == session && t.name == name)
            .cloned()
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))
    }

    fn audit_at(&self) -> String {
        chrono::DateTime::from_timestamp_millis((self.clock)() as i64)
            .map(|t| t.with_timezone(&chrono::Local).to_rfc3339())
            .unwrap_or_default()
    }

    /// Notes that grants of `team` were revoked; a trail that cannot be written is logged.
    fn note_revoked(&self, team: &Team, n: usize, why: &str) {
        if n == 0 {
            return;
        }
        let line = AuditLine {
            at: self.audit_at(),
            persona: "studio".into(),
            action: "grant".into(),
            summary: format!("{n} grant dicabut: {why}"),
            by: "user".into(),
            result: "dicabut".into(),
            ..AuditLine::default()
        };
        if let Err(e) = audit::append(Path::new(&team.results_dir), &line) {
            eprintln!("jejak {}: {e}", team.name);
        }
    }

    /// What the settings and STUDIO.md say about full auto for `cwd`, for the mode dialog.
    pub fn auto_check(&self, cwd: &str) -> AutoCheck {
        let settings = self.studio.get();
        let path = Path::new(cwd);
        let layer = load_layer(path, &settings);
        let allow = repo_key(path).and_then(|k| settings.auto_allow.get(&k).cloned()).unwrap_or_default();
        AutoCheck {
            blockers: full_auto_blockers(settings.enabled, layer.as_ref()),
            targets: layer.as_ref().map(|l| l.external_targets()).unwrap_or_default(),
            suggested: layer.as_ref().map(|l| l.front.auto.external.clone()).unwrap_or_default(),
            allow,
        }
    }

    /// The checks of full auto, run before anything is changed or launched: blockers, the
    /// scope, and the policy snapshot. `existing` is the run the team already has.
    pub(crate) fn prepare_full_auto(
        &self,
        cwd: &str,
        kind: TeamKind,
        scope: Option<&ScopeReq>,
        existing: Option<&AutoRun>,
    ) -> Result<(AutoRun, Vec<String>), String> {
        let settings = self.studio.get();
        let path = Path::new(cwd);
        let layer = load_layer(path, &settings);
        let blockers = full_auto_blockers(settings.enabled, layer.as_ref());
        if !blockers.is_empty() {
            return Err(blockers.join("; "));
        }
        let layer = layer.ok_or("STUDIO.md tidak ditemukan untuk project ini")?;
        let now = (self.clock)();
        let allow = repo_key(path).and_then(|k| settings.auto_allow.get(&k).cloned()).unwrap_or_default();
        let policy: AutoPolicy = take_policy(&layer, &allow, now)?;
        let run = match (scope, existing) {
            (Some(_), Some(old)) if !old.finished => return Err("Lingkup lama belum selesai; belum bisa diganti".into()),
            (Some(req), _) => {
                let (items, min) = validate_scope(req, kind)?;
                AutoRun {
                    scope: req.kind,
                    source: req.source.trim().to_string(),
                    items_set: !items.is_empty(),
                    items,
                    qa_check_min: min,
                    last_qa_check_ms: now,
                    finished: false,
                    policy,
                }
            }
            (None, Some(old)) if !old.finished => AutoRun { policy, ..old.clone() },
            (None, Some(_)) => return Err("Lingkup lama sudah selesai; pilih lingkup baru".into()),
            (None, None) => return Err("Pilih lingkup untuk mode full auto".into()),
        };
        let warnings = allow_warnings(&run.policy.allow, run.scope);
        Ok((run, warnings))
    }

    /// Tells every live member the mode is full auto; the orchestrator also gets its start.
    pub(crate) async fn announce_full_auto(self: &Arc<Self>, team: &Team) {
        let Some(run) = team.auto.as_ref() else { return };
        let allow = if run.policy.allow.is_empty() { "tidak ada".to_string() } else { run.policy.allow.join(", ") };
        let base = format!("Mode tim sekarang Full auto. Tindakan yang jalan sendiri: {allow}. Panggil team_config() untuk aturan mode ini.");
        let first = run.source.lines().next().unwrap_or("");
        for m in team.members.iter().filter(|m| alive(m)) {
            let text = if m.role == crate::studio::personas::Role::Orchestrator {
                format!(
                    "{base} Tulis ulang ringkasan '## Definisi selesai' ke laporan-awal.md di folder hasil tim, lalu mulai lingkup: {} {first}.",
                    run.scope.word()
                )
            } else {
                base.clone()
            };
            self.send_studio(&team.session, &m.pane, None, &text).await;
        }
    }

    /// Sets or clears the `[auto]` title of a pane by the team's mode. A failure is logged.
    pub(crate) async fn apply_auto_label(&self, session: &str, team: &Team, member: &Member) {
        let params = if team.mode == TeamMode::FullAuto {
            let label = persona(&member.persona).map_or(member.persona.as_str(), |p| p.label);
            let title = match &member.task_id {
                Some(t) => format!("[auto] {label} · {t}"),
                None => format!("[auto] {label}"),
            };
            json!({ "pane_id": member.pane, "source": LABEL_SOURCE, "title": title })
        } else {
            json!({ "pane_id": member.pane, "source": LABEL_SOURCE, "clear_title": true })
        };
        if let Err(e) = self.api.call(session, "pane.report_metadata", params).await {
            eprintln!("label auto {}: {e}", member.pane);
        }
    }

    pub(crate) async fn label_team(&self, team: &Team) {
        for m in team.members.iter().filter(|m| alive(m)) {
            self.apply_auto_label(&team.session, team, m).await;
        }
    }

    pub async fn set_mode(
        self: &Arc<Self>,
        session: &str,
        name: &str,
        mode: TeamMode,
        scope: Option<ScopeReq>,
    ) -> Result<ModeResult, String> {
        let team = self.live_team(session, name)?;
        match mode {
            TeamMode::FullAuto => {
                let (run, warnings) = self.prepare_full_auto(&team.cwd, team.kind, scope.as_ref(), team.auto.as_ref())?;
                let saved = self
                    .mutate(|f| {
                        let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                        t.mode = TeamMode::FullAuto;
                        t.auto = Some(run);
                        Some(t.clone())
                    })?
                    .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
                self.announce_full_auto(&saved).await;
                self.label_team(&saved).await;
                Ok(ModeResult { team: saved, warnings })
            }
            TeamMode::Manual => {
                if team.mode == TeamMode::Manual {
                    return Ok(ModeResult { team, warnings: Vec::new() });
                }
                let revoked = self.grants.lock().unwrap_or_else(|p| p.into_inner()).revoke_team(session, name);
                self.note_revoked(&team, revoked, "mode kembali ke Manual");
                let saved = self
                    .mutate(|f| {
                        let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                        t.mode = TeamMode::Manual;
                        Some(t.clone())
                    })?
                    .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
                for m in saved.members.iter().filter(|m| alive(m)) {
                    self.send_studio(session, &m.pane, None, "Mode tim sekarang Manual: tanya user untuk acc hasil, revisi, dan merge.").await;
                }
                self.label_team(&saved).await;
                Ok(ModeResult { team: saved, warnings: Vec::new() })
            }
        }
    }

    pub async fn pause(self: &Arc<Self>, session: &str, name: &str) -> Result<Team, String> {
        let team = self.live_team(session, name)?;
        if team.paused {
            return Ok(team);
        }
        let revoked = self.grants.lock().unwrap_or_else(|p| p.into_inner()).revoke_team(session, name);
        self.note_revoked(&team, revoked, "tim dijeda");
        let saved = self
            .mutate(|f| {
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                t.paused = true;
                Some(t.clone())
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
        for m in saved.members.iter().filter(|m| alive(m)) {
            self.send_studio(
                session,
                &m.pane,
                None,
                "Tim dijeda oleh user. Selesaikan langkah yang sedang jalan, jangan mulai tugas baru, tunggu pesan lanjut.",
            )
            .await;
        }
        Ok(saved)
    }

    pub async fn resume(self: &Arc<Self>, session: &str, name: &str) -> Result<Team, String> {
        let team = self.live_team(session, name)?;
        if !team.paused {
            return Ok(team);
        }
        let saved = self
            .mutate(|f| {
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                t.paused = false;
                Some(t.clone())
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
        for m in saved.members.iter().filter(|m| alive(m)) {
            self.send_studio(session, &m.pane, None, "Tim dilanjutkan.").await;
        }
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::lease::LeaseHolder;
    use crate::control::ReplySink;
    use crate::model::AgentStatus;
    use crate::team::auto::scope::{ItemState, ScopeKind};
    use crate::team::ops::TeamOp;
    use crate::team::service::tests::{Fx, fx, req, set};

    fn write_project(f: &Fx, done: bool) {
        let body = if done { "## Definisi selesai\nLolos review.\n" } else { "## Lain\nx\n" };
        std::fs::write(f.repo.path().join("STUDIO.md"), format!("---\nauto:\n  makefile: ops/studio.mk\n---\n{body}")).unwrap();
        std::fs::create_dir_all(f.repo.path().join("ops")).unwrap();
        std::fs::write(f.repo.path().join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        let key = repo_key(f.repo.path()).unwrap();
        set(f, |s| {
            s.auto_allow.insert(key, vec!["push".into()]);
        });
    }

    fn scope(kind: ScopeKind, source: &str) -> ScopeReq {
        ScopeReq { kind, source: source.into(), qa_check_min: None }
    }

    fn idle(f: &Fx) {
        f.panes.set("kerja", &[("w1:p1", AgentStatus::Idle), ("w1:p2", AgentStatus::Idle)]);
    }

    fn prompts(f: &Fx) -> Vec<(String, String)> {
        f.api
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.1 == "agent.prompt")
            .map(|c| (c.2["target"].as_str().unwrap().to_string(), c.2["text"].as_str().unwrap().to_string()))
            .collect()
    }

    fn metadata(f: &Fx) -> Vec<serde_json::Value> {
        f.api.calls.lock().unwrap().iter().filter(|c| c.1 == "pane.report_metadata").map(|c| c.2.clone()).collect()
    }

    async fn team(f: &Fx) {
        f.svc.create_team(req(f, &["senior-fe"])).await.unwrap();
        f.api.calls.lock().unwrap().clear();
    }

    fn holder(pane: &str) -> LeaseHolder {
        LeaseHolder { session: "kerja".into(), pane: pane.into() }
    }

    #[tokio::test]
    async fn set_mode_full_auto_snapshots_policy() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        idle(&f);
        let r = f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Plans, "a.md\nb.md"))).await.unwrap();
        let auto = r.team.auto.as_ref().unwrap();
        assert_eq!(r.team.mode, TeamMode::FullAuto);
        assert_eq!(auto.policy.allow, vec!["push"]);
        assert_eq!(auto.items.len(), 2);
        let sent = prompts(&f);
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent.iter().all(|(_, t)| t.contains("Mode tim sekarang Full auto. Tindakan yang jalan sendiri: push.")));
        let orch = sent.iter().find(|(to, _)| to == "w1:p1").unwrap();
        assert!(orch.1.contains("laporan-awal.md") && orch.1.contains("lingkup: plans a.md"), "{}", orch.1);
        assert!(!sent.iter().find(|(to, _)| to == "w1:p2").unwrap().1.contains("laporan-awal.md"));
        let meta = metadata(&f);
        assert_eq!(meta.len(), 2);
        assert!(meta.iter().all(|m| m["title"].as_str().unwrap().starts_with("[auto] ") && m["source"] == "adinverse-studio"));
        assert_eq!(meta.iter().filter(|m| m["pane_id"] == "w1:p1").count(), 1);
        assert_eq!(f.svc.view().teams[0].auto.as_ref().unwrap().policy.allow, vec!["push"]);
    }

    #[tokio::test]
    async fn set_mode_blocked_lists_reasons() {
        let f = fx();
        write_project(&f, false);
        team(&f).await;
        idle(&f);
        let e = f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Plans, "a.md"))).await.unwrap_err();
        assert!(e.contains("Definisi selesai"), "{e}");
        assert_eq!(f.svc.view().teams[0].mode, TeamMode::Manual);
        assert!(prompts(&f).is_empty());
        assert!(metadata(&f).is_empty());
    }

    #[tokio::test]
    async fn set_mode_needs_scope() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        let e = f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, None).await.unwrap_err();
        assert_eq!(e, "Pilih lingkup untuk mode full auto");
    }

    #[tokio::test]
    async fn warnings_for_company_qa() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        let r = f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Query, "status = \"Dikerjakan\""))).await.unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("Serah terima ke QA perusahaan")), "{:?}", r.warnings);
    }

    #[tokio::test]
    async fn create_full_auto_checks_before_herdr() {
        let f = fx();
        write_project(&f, true);
        let mut r = req(&f, &["senior-fe"]);
        r.mode = TeamMode::FullAuto;
        r.scope = None;
        assert_eq!(f.svc.create_team(r).await.unwrap_err(), "Pilih lingkup untuk mode full auto");
        assert_eq!(f.api.count("workspace.create"), 0);
        assert!(f.svc.view().teams.is_empty());
    }

    #[tokio::test]
    async fn create_full_auto_announces() {
        let f = fx();
        write_project(&f, true);
        let mut r = req(&f, &["senior-fe"]);
        r.mode = TeamMode::FullAuto;
        r.scope = Some(scope(ScopeKind::Plans, "a.md"));
        let t = f.svc.create_team(r).await.unwrap();
        assert_eq!(t.mode, TeamMode::FullAuto);
        assert_eq!(t.auto.as_ref().unwrap().items.len(), 1);
        assert_eq!(metadata(&f).len(), 2);
        idle(&f);
        f.svc.deliver_ready().await;
        let sent = prompts(&f);
        assert!(sent.iter().any(|(to, t)| to == "w1:p1" && t.contains("laporan-awal.md")), "{sent:?}");
    }

    #[tokio::test]
    async fn pause_blocks_work_and_holds_messages() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        f.panes.set("kerja", &[("w1:p1", AgentStatus::Working), ("w1:p2", AgentStatus::Working)]);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let say = |to: &str| TeamOp::SendMessage { to: to.into(), text: "catatan".into(), task: None };
        // A report from the senior waits in the orchestrator's queue.
        let v = f.svc.handle(holder("w1:p2"), say("w1:p1"), &out).await.unwrap();
        assert_eq!(v["queued"], true);
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        let spawn = TeamOp::SpawnAssistant { field: None, kind: None, title: None, task: "x".into(), cwd: None, branch: None, timeout_s: 1 };
        assert_eq!(f.svc.handle(holder("w1:p2"), spawn, &out).await.unwrap_err(), "Tim epic-toko dijeda");
        let e = f.svc.handle(holder("w1:p1"), say("w1:p2"), &out).await.unwrap_err();
        assert!(e.contains("dijeda"), "{e}");
        f.panes.set("kerja", &[("w1:p1", AgentStatus::Idle), ("w1:p2", AgentStatus::Idle)]);
        f.svc.deliver_ready().await;
        let sent: Vec<String> = prompts(&f).into_iter().filter(|(to, _)| to == "w1:p1").map(|p| p.1).collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("Tim dijeda oleh user"), "{sent:?}");
        // Pausing again says nothing more.
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        f.svc.resume("kerja", "epic-toko").await.unwrap();
        for s in [AgentStatus::Working, AgentStatus::Idle] {
            f.panes.set("kerja", &[("w1:p1", s), ("w1:p2", s)]);
            f.svc.deliver_ready().await;
        }
        let sent: Vec<String> = prompts(&f).into_iter().filter(|(to, _)| to == "w1:p1").map(|p| p.1).collect();
        assert!(sent.iter().any(|t| t.contains("catatan")), "{sent:?}");
        assert_eq!(sent.iter().filter(|t| t.contains("Tim dijeda oleh user")).count(), 1);
    }

    #[tokio::test]
    async fn back_to_manual_clears_label_keeps_items() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        idle(&f);
        f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Plans, "a.md"))).await.unwrap();
        f.api.calls.lock().unwrap().clear();
        let r = f.svc.set_mode("kerja", "epic-toko", TeamMode::Manual, None).await.unwrap();
        assert_eq!(r.team.mode, TeamMode::Manual);
        let meta = metadata(&f);
        assert_eq!(meta.len(), 2);
        assert!(meta.iter().all(|m| m["clear_title"] == true));
        let auto = r.team.auto.unwrap();
        assert_eq!(auto.items.len(), 1);
        assert_eq!(auto.items[0].state, ItemState::Antre);
    }
}
