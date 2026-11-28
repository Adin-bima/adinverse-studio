//! Mode changes, pause/resume and the `[auto]` pane label of a team.

use super::approvals::{ApprovalEntry, ApprovalKind, GRANT_TTL_MS, Grant, approval_id};
use super::audit::{self, AuditLine};
use super::makecall::{command_for, validate_args};
use super::policy::{AutoPolicy, MAX_MAKEFILE_BYTES, canon, full_auto_blockers, take_policy};
use super::scope::{AutoRun, ItemState, Progress, ScopeReq, allow_warnings, final_report, progress, validate_scope};
use crate::gate::lease::LeaseHolder;
use crate::studio::layer::{load_layer, repo_key};
use crate::studio::personas::persona;
use crate::team::lifecycle::RetireWhy;
use crate::team::model::*;
use crate::team::service::TeamService;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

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
                let saved = self
                    .mutate(|f| {
                        let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                        t.mode = TeamMode::Manual;
                        Some(t.clone())
                    })?
                    .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
                let revoked = self.grants.lock().unwrap_or_else(|p| p.into_inner()).revoke_team(session, name);
                self.note_revoked(&team, revoked, "mode kembali ke Manual");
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
        let saved = self
            .mutate(|f| {
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                t.paused = true;
                Some(t.clone())
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
        let revoked = self.grants.lock().unwrap_or_else(|p| p.into_inner()).revoke_team(session, name);
        self.note_revoked(&team, revoked, "tim dijeda");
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

/// Event with the pending approvals of every live team.
pub const EV_APPROVALS: &str = "approvals-changed";

const MAX_SUMMARY_CHARS: usize = 500;

/// What removing an approval entry found.
enum Removal {
    Removed,
    Paused,
    Gone,
}

impl TeamService {
    /// Pending approvals of every live team.
    pub fn approvals(&self) -> Vec<ApprovalEntry> {
        self.lock().live().flat_map(|t| t.approvals.iter().cloned()).collect()
    }

    fn emit_approvals(&self) {
        self.emitter.emit(EV_APPROVALS, json!({ "approvals": self.approvals() }));
    }

    /// The next `ap<n>`: above every number in the lists and every number handed out before.
    fn alloc_approval_id(&self, f: &TeamsFile) -> String {
        let max = f
            .live()
            .flat_map(|t| t.approvals.iter())
            .filter_map(|a| a.id.strip_prefix("ap")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        let mut cur = self.approval_seq.load(Ordering::SeqCst);
        loop {
            let next = cur.max(max) + 1;
            match self.approval_seq.compare_exchange(cur, next, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return approval_id(next),
                Err(seen) => cur = seen,
            }
        }
    }

    fn trail(&self, team: &Team, mut line: AuditLine) {
        line.at = self.audit_at();
        if let Err(e) = audit::append(Path::new(&team.results_dir), &line) {
            eprintln!("jejak {}: {e}", team.name);
        }
    }

    /// Targets a team may ask for: the snapshot when it has one, else the project layer now.
    fn external_targets_of(&self, team: &Team) -> Vec<String> {
        match team.effective_policy() {
            Some(p) if !p.targets.is_empty() => p.targets.clone(),
            _ => load_layer(Path::new(&team.cwd), &self.studio.get()).map(|l| l.external_targets()).unwrap_or_default(),
        }
    }

    /// Canonical path of the team Makefile: the snapshot's, or (Manual from the start) the
    /// layer's now. A missing Makefile is the blocker text.
    fn makefile_of(&self, team: &Team) -> Result<String, String> {
        let path = match team.effective_policy() {
            Some(p) if !p.makefile.is_empty() => PathBuf::from(&p.makefile),
            _ => {
                let layer = load_layer(Path::new(&team.cwd), &self.studio.get()).ok_or("STUDIO.md tidak ditemukan untuk project ini")?;
                canon(layer.makefile_path().ok_or("auto.makefile belum diisi di STUDIO.md")?)
            }
        };
        if !path.is_file() {
            return Err(format!("Makefile tim tidak ditemukan: {}", path.display()));
        }
        Ok(path.to_string_lossy().into_owned())
    }

    fn live_member(&self, h: &LeaseHolder) -> Option<(Team, Member)> {
        let f = self.lock();
        let (t, m) = f.member(&h.session, &h.pane)?;
        (m.state != MemberState::Failed).then(|| (t.clone(), m.clone()))
    }

    /// Issues an auto grant when the team is, right now, full auto, running and has `target` on
    /// its allow list. The state is rechecked and the grant issued under the lock `pause` and
    /// `set_mode` write with, so a grant can never be issued after them, and one issued before is
    /// revoked by them (they revoke after changing state).
    fn issue_auto(&self, team: &Team, pane: &str, target: &str, args: &[String], now: u64) -> Result<Option<String>, String> {
        self.mutate(|f| {
            let t = f.live().find(|t| t.session == team.session && t.name == team.name)?;
            let allowed = t.mode == TeamMode::FullAuto
                && !t.paused
                && t.auto.as_ref().is_some_and(|a| !a.finished && a.policy.allow.iter().any(|x| x == target));
            if !allowed {
                return None;
            }
            let id = self.alloc_approval_id(f);
            self.grants.lock().unwrap_or_else(|p| p.into_inner()).issue(Grant {
                id: id.clone(),
                session: team.session.clone(),
                team: team.name.clone(),
                pane: pane.to_string(),
                target: target.to_string(),
                args: args.to_vec(),
                by_user: false,
                expires_ms: now + GRANT_TTL_MS,
            });
            Some(id)
        })
    }

    /// `request_approval`: approved now (full auto, target allowed) or a pending entry the
    /// user decides in the list. Never waits.
    pub(crate) fn request_approval(&self, holder: &LeaseHolder, target: &str, summary: &str, args: Vec<String>) -> Result<Value, String> {
        let (team, member) = self.live_member(holder).ok_or("pane ini bukan anggota tim Studio")?;
        if let Err(reason) = Self::guard_work(&team) {
            return Ok(json!({ "status": "rejected", "reason": reason }));
        }
        if !self.external_targets_of(&team).iter().any(|t| t == target) {
            return Err(format!("Target {target} bukan tindakan keluar terdaftar"));
        }
        let summary = summary.trim();
        let n = summary.chars().count();
        if n == 0 || n > MAX_SUMMARY_CHARS {
            return Err("Ringkasan 1 sampai 500 karakter".into());
        }
        validate_args(&args)?;
        let makefile = self.makefile_of(&team)?;
        let now = (self.clock)();
        let issued = self.issue_auto(&team, &holder.pane, target, &args, now)?;
        if let Some(id) = issued {
            self.trail(
                &team,
                AuditLine {
                    pane: holder.pane.clone(),
                    persona: member.persona.clone(),
                    action: target.to_string(),
                    args: args.clone(),
                    summary: summary.to_string(),
                    by: "auto".into(),
                    result: "diizinkan".into(),
                    approval: Some(id.clone()),
                    ..AuditLine::default()
                },
            );
            return Ok(json!({ "status": "approved", "id": id, "command": command_for(&makefile, target, &args), "expires_s": GRANT_TTL_MS / 1000 }));
        }
        let (session, name) = (team.session.clone(), team.name.clone());
        let entry = |id: String| ApprovalEntry {
            id,
            session: session.clone(),
            team: name.clone(),
            pane: holder.pane.clone(),
            persona: member.persona.clone(),
            kind: ApprovalKind::Action,
            target: Some(target.to_string()),
            args: args.clone(),
            summary: summary.to_string(),
            item: None,
            created_ms: now,
        };
        let (id, created) = self
            .mutate(|f| {
                let id = self.alloc_approval_id(f);
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                if let Some(same) = t.approvals.iter().find(|a| {
                    a.kind == ApprovalKind::Action && a.pane == holder.pane && a.target.as_deref() == Some(target) && a.args == args
                }) {
                    return Some((same.id.clone(), false));
                }
                t.approvals.push(entry(id.clone()));
                Some((id, true))
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))?;
        if created {
            self.notifier.alert(&format!("Butuh approval: {name}"), &format!("{target}: {summary}"));
            self.emit_approvals();
        }
        Ok(json!({ "status": "pending", "id": id }))
    }

    /// Drops entry `id` of a team. With `unpaused`, a paused team keeps it.
    fn remove_entry(&self, session: &str, name: &str, id: &str, unpaused: bool) -> Result<Removal, String> {
        self.mutate(|f| {
            let Some(t) = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name) else {
                return Removal::Gone;
            };
            if unpaused && t.paused {
                return Removal::Paused;
            }
            let before = t.approvals.len();
            t.approvals.retain(|a| a.id != id);
            if t.approvals.len() < before { Removal::Removed } else { Removal::Gone }
        })
    }

    /// The user's answer to an entry of the approval list. Only this click makes a grant for
    /// a target outside the allow list; nothing an agent sends does.
    pub async fn decide(self: &Arc<Self>, id: &str, approve: bool, reason: Option<String>) -> Result<(), String> {
        let found = self.lock().live().find_map(|t| t.approvals.iter().find(|a| a.id == id).map(|a| (t.clone(), a.clone())));
        let (team, entry) = found.ok_or_else(|| format!("Approval {id} tidak ditemukan"))?;
        if approve && team.paused && entry.kind != ApprovalKind::Decision {
            return Err(format!("Tim {} dijeda; lanjutkan dulu", team.name));
        }
        let result = match entry.kind {
            ApprovalKind::Decision => return Err("Keputusan dijawab di pane orchestrator".into()),
            ApprovalKind::Action => self.decide_action(&team, &entry, approve, reason).await,
            ApprovalKind::MakefileChanged => self.decide_makefile(&team, &entry, approve).await,
        };
        if result.is_ok() {
            self.emit_approvals();
        }
        result
    }

    async fn decide_action(self: &Arc<Self>, team: &Team, entry: &ApprovalEntry, approve: bool, reason: Option<String>) -> Result<(), String> {
        let target = entry.target.clone().unwrap_or_default();
        let mut line = AuditLine {
            pane: entry.pane.clone(),
            persona: entry.persona.clone(),
            action: target.clone(),
            args: entry.args.clone(),
            summary: entry.summary.clone(),
            by: "user".into(),
            approval: Some(entry.id.clone()),
            ..AuditLine::default()
        };
        if !approve {
            match self.remove_entry(&entry.session, &entry.team, &entry.id, false)? {
                Removal::Removed => {}
                _ => return Err(format!("Approval {} tidak ditemukan", entry.id)),
            }
            let why = reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
            let tail = why.as_ref().map(|r| format!(": {r}")).unwrap_or_default();
            line.result = "ditolak".into();
            line.note = why;
            self.trail(team, line);
            self.send_studio(&entry.session, &entry.pane, None, &format!("Approval {} untuk {target} ditolak oleh user{tail}.", entry.id)).await;
            return Ok(());
        }
        let makefile = self.makefile_of(team)?;
        let command = command_for(&makefile, &target, &entry.args);
        let now = (self.clock)();
        // Issued before the entry goes, taken back when the entry cannot go (paused or
        // already decided): a grant never outlives a failed decision.
        self.grants.lock().unwrap_or_else(|p| p.into_inner()).issue(Grant {
            id: entry.id.clone(),
            session: entry.session.clone(),
            team: entry.team.clone(),
            pane: entry.pane.clone(),
            target: target.clone(),
            args: entry.args.clone(),
            by_user: true,
            expires_ms: now + GRANT_TTL_MS,
        });
        let removal = self.remove_entry(&entry.session, &entry.team, &entry.id, true);
        if !matches!(removal, Ok(Removal::Removed)) {
            let _ = self.grants.lock().unwrap_or_else(|p| p.into_inner()).consume(&entry.session, &entry.pane, &target, &entry.args, now);
        }
        match removal? {
            Removal::Removed => {}
            Removal::Paused => return Err(format!("Tim {} dijeda; lanjutkan dulu", entry.team)),
            Removal::Gone => return Err(format!("Approval {} tidak ditemukan", entry.id)),
        }
        line.result = "diizinkan".into();
        self.trail(team, line);
        self.send_studio(
            &entry.session,
            &entry.pane,
            None,
            &format!("Approval {} untuk {target} disetujui. Jalankan sekali dalam 10 menit: {command}", entry.id),
        )
        .await;
        Ok(())
    }

    async fn decide_makefile(self: &Arc<Self>, team: &Team, entry: &ApprovalEntry, approve: bool) -> Result<(), String> {
        let mut line = AuditLine {
            pane: entry.pane.clone(),
            persona: entry.persona.clone(),
            action: "makefile".into(),
            summary: entry.summary.clone(),
            by: "user".into(),
            approval: Some(entry.id.clone()),
            result: if approve { "diizinkan" } else { "ditolak" }.into(),
            ..AuditLine::default()
        };
        if !approve {
            if !matches!(self.remove_entry(&entry.session, &entry.team, &entry.id, false)?, Removal::Removed) {
                return Err(format!("Approval {} tidak ditemukan", entry.id));
            }
            self.trail(team, line);
            return Ok(());
        }
        let path = team.effective_policy().map(|p| p.makefile.clone()).filter(|p| !p.is_empty()).ok_or("Tim ini tidak punya snapshot Makefile")?;
        let text = std::fs::read_to_string(&path).map_err(|_| format!("Makefile tim tidak ditemukan: {path}"))?;
        if text.len() > MAX_MAKEFILE_BYTES {
            return Err("Makefile tim lebih dari 64 KB".into());
        }
        let outcome = self.mutate(|f| {
            let Some(t) = f.teams.iter_mut().find(|t| !t.closed && t.session == entry.session && t.name == entry.team) else {
                return Removal::Gone;
            };
            if t.paused {
                return Removal::Paused;
            }
            let before = t.approvals.len();
            t.approvals.retain(|a| a.id != entry.id);
            if t.approvals.len() == before {
                return Removal::Gone;
            }
            if let Some(p) = t.effective_policy_mut() {
                p.makefile_text = text.clone();
            }
            Removal::Removed
        })?;
        match outcome {
            Removal::Removed => {}
            Removal::Paused => return Err(format!("Tim {} dijeda; lanjutkan dulu", entry.team)),
            Removal::Gone => return Err(format!("Approval {} tidak ditemukan", entry.id)),
        }
        line.note = Some("snapshot Makefile diperbarui".into());
        self.trail(team, line);
        let orch = team.members.iter().find(|m| m.role == crate::studio::personas::Role::Orchestrator && alive(m));
        if let Some(o) = orch {
            self.send_studio(&entry.session, &o.pane, None, "Makefile tim disetujui ulang.").await;
        }
        Ok(())
    }

    /// Answers every `Action` entry of a team (not the Makefile change, which needs its own click); returns how many.
    pub async fn decide_team(self: &Arc<Self>, session: &str, team: &str, approve: bool) -> Result<usize, String> {
        let t = self.live_team(session, team)?;
        if approve && t.paused {
            return Err(format!("Tim {} dijeda; lanjutkan dulu", t.name));
        }
        // A Makefile change is never part of "approve all": the user reads its diff and clicks it alone.
        let ids: Vec<String> = t.approvals.iter().filter(|a| a.kind == ApprovalKind::Action).map(|a| a.id.clone()).collect();
        let mut done = 0;
        for id in ids {
            match self.decide(&id, approve, None).await {
                Ok(()) => done += 1,
                // Answered by someone else meanwhile.
                Err(e) if e.ends_with("tidak ditemukan") => {}
                Err(e) => return Err(e),
            }
        }
        Ok(done)
    }

    /// For the hook of a team pane: may `holder` run this team Makefile call now? The hook has
    /// identified the Makefile; here the Makefile content is checked against the snapshot.
    /// Uses up the one-time grant on success. Replies `{ok, reason?}`.
    pub fn consume_grant(&self, holder: &LeaseHolder, target: &str, args: &[String]) -> Value {
        let no = |reason: String| json!({ "ok": false, "reason": reason });
        let Some((team, member)) = self.live_member(holder) else {
            return no("Makefile tim hanya untuk anggota tim Studio".into());
        };
        if team.paused {
            return no(format!("Tim {} dijeda", team.name));
        }
        let snapshot = team.effective_policy().filter(|p| !p.makefile.is_empty());
        let expected = match snapshot {
            Some(p) => PathBuf::from(&p.makefile),
            None => match load_layer(Path::new(&team.cwd), &self.studio.get()).and_then(|l| l.makefile_path()) {
                Some(p) => canon(p),
                None => return no("Makefile tim tidak ditemukan untuk project ini".into()),
            },
        };
        // Every mode has a snapshot unless the team started without a Makefile.
        if let Some(p) = snapshot {
            let same = std::fs::read_to_string(&expected).is_ok_and(|now| now == p.makefile_text);
            if !same {
                self.note_makefile_changed(&team, holder, &member);
                return no("Makefile tim berubah sejak mode dipilih; minta user menyetujui di daftar approval".into());
            }
        }
        let now = (self.clock)();
        let grant = self.grants.lock().unwrap_or_else(|p| p.into_inner()).consume(&holder.session, &holder.pane, target, args, now);
        match grant {
            Err(reason) => no(reason),
            Ok(g) => {
                self.trail(
                    &team,
                    AuditLine {
                        pane: holder.pane.clone(),
                        persona: member.persona.clone(),
                        action: target.to_string(),
                        args: args.to_vec(),
                        by: if g.by_user { "user" } else { "auto" }.into(),
                        result: "dijalankan".into(),
                        approval: Some(g.id),
                        ..AuditLine::default()
                    },
                );
                json!({ "ok": true })
            }
        }
    }

    /// One pending "Makefile tim berubah" entry per team, however often the call is retried.
    fn note_makefile_changed(&self, team: &Team, holder: &LeaseHolder, member: &Member) {
        let now = (self.clock)();
        let summary = {
            let snap = team.effective_policy().map(|p| (p.makefile.as_str(), p.makefile_text.as_str()));
            let now_text = snap.and_then(|(path, _)| std::fs::read_to_string(path).ok()).unwrap_or_default();
            format!("Makefile tim berubah sejak mode dipilih. Perubahan:\n{}", line_diff(snap.map_or("", |s| s.1), &now_text))
        };
        let created = self.mutate(|f| {
            let t = f.teams.iter_mut().find(|t| !t.closed && t.session == team.session && t.name == team.name)?;
            if t.approvals.iter().any(|a| a.kind == ApprovalKind::MakefileChanged) {
                return Some(false);
            }
            let id = self.alloc_approval_id(&*f);
            let t = f.teams.iter_mut().find(|t| !t.closed && t.session == team.session && t.name == team.name)?;
            t.approvals.push(ApprovalEntry {
                id,
                session: team.session.clone(),
                team: team.name.clone(),
                pane: holder.pane.clone(),
                persona: member.persona.clone(),
                kind: ApprovalKind::MakefileChanged,
                target: None,
                args: Vec::new(),
                summary: summary.clone(),
                item: None,
                created_ms: now,
            });
            Some(true)
        });
        match created {
            Ok(Some(true)) => {
                self.notifier.alert(&format!("Makefile tim berubah: {}", team.name), "Setujui ulang di daftar approval");
                self.emit_approvals();
            }
            Ok(_) => {}
            Err(e) => eprintln!("approval Makefile {}: {e}", team.name),
        }
    }

    /// `report_action`: the result of an approved action, into the trail. Only the pane the
    /// approval was issued to may report it.
    pub(crate) fn report_action(&self, holder: &LeaseHolder, approval: &str, ok: bool, note: Option<String>) -> Result<Value, String> {
        let (team, member) = self.live_member(holder).ok_or("pane ini bukan anggota tim Studio")?;
        let text = std::fs::read_to_string(Path::new(&team.results_dir).join(audit::AUDIT_FILE)).unwrap_or_default();
        let owned = text
            .lines()
            .filter_map(|l| serde_json::from_str::<AuditLine>(l).ok())
            .find(|l| l.approval.as_deref() == Some(approval) && l.pane == holder.pane && l.result == "diizinkan")
            .ok_or_else(|| format!("Approval {approval} bukan milik pane ini"))?;
        let note = note.map(|n| n.trim().chars().take(MAX_SUMMARY_CHARS).collect::<String>()).filter(|n| !n.is_empty());
        self.trail(
            &team,
            AuditLine {
                pane: holder.pane.clone(),
                persona: member.persona.clone(),
                action: owned.action,
                args: owned.args,
                summary: owned.summary,
                by: owned.by,
                result: if ok { "ok" } else { "gagal" }.into(),
                note,
                approval: Some(approval.to_string()),
                ..AuditLine::default()
            },
        );
        Ok(json!({ "logged": true }))
    }
}

const MAX_ITEMS_NOTE: usize = 500;

impl TeamService {
    /// The caller as the live orchestrator of a team that has a full-auto scope.
    fn scope_caller(&self, holder: &LeaseHolder) -> Result<(Team, Member), String> {
        let (team, member) = self.live_member(holder).ok_or("pane ini bukan anggota tim Studio")?;
        if member.role != crate::studio::personas::Role::Orchestrator {
            return Err("Hanya orchestrator yang mengatur lingkup".into());
        }
        if team.auto.is_none() {
            return Err("Tim ini tidak punya lingkup full auto".into());
        }
        Ok((team, member))
    }

    /// `auto_set_items`: epic and query scopes get their items once, from the orchestrator.
    pub(crate) fn auto_set_items(&self, holder: &LeaseHolder, items: Vec<crate::team::ops::ItemReq>) -> Result<Value, String> {
        let (team, _) = self.scope_caller(holder)?;
        Self::guard_work(&team)?;
        let now = (self.clock)();
        let pairs: Vec<(String, String)> = items.into_iter().map(|i| (i.id.trim().to_string(), i.title.trim().to_string())).collect();
        let (session, name) = (team.session.clone(), team.name.clone());
        let n = self
            .mutate(|f| {
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                Some(super::scope::set_items(t.auto.as_mut()?, pairs, now))
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))??;
        Ok(json!({ "items": n }))
    }

    /// `auto_progress`: one item changes state. Stuck items reach the user's list, the last
    /// `selesai` writes the final report and finishes the team.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn auto_progress(
        self: &Arc<Self>,
        holder: &LeaseHolder,
        item: &str,
        state: ItemState,
        note: Option<String>,
        commit: Option<String>,
        pr: Option<String>,
        qa: Option<String>,
    ) -> Result<Value, String> {
        let (team, member) = self.scope_caller(holder)?;
        let now = (self.clock)();
        let (session, name) = (team.session.clone(), team.name.clone());
        let note_for_entry = note.clone().map(|n| n.trim().chars().take(MAX_ITEMS_NOTE).collect::<String>());
        let outcome = self
            .mutate(|f| {
                let id = if state == ItemState::Buntu { self.alloc_approval_id(f) } else { String::new() };
                let t = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name)?;
                let run = t.auto.as_mut()?;
                let first_qa = state == ItemState::NungguQa && !run.items.iter().any(|i| i.state == ItemState::NungguQa && i.id != item);
                let p = match progress(run, item, state, note, commit, pr, qa, now) {
                    Ok(p) => p,
                    Err(e) => return Some(Err(e)),
                };
                if first_qa {
                    run.last_qa_check_ms = now;
                }
                if state != ItemState::Buntu {
                    t.approvals.retain(|a| !(a.kind == ApprovalKind::Decision && a.item.as_deref() == Some(item)));
                }
                if p == Progress::BecameStuck {
                    t.approvals.push(ApprovalEntry {
                        id,
                        session: session.clone(),
                        team: name.clone(),
                        pane: holder.pane.clone(),
                        persona: member.persona.clone(),
                        kind: ApprovalKind::Decision,
                        target: None,
                        args: Vec::new(),
                        summary: note_for_entry.clone().unwrap_or_default(),
                        item: Some(item.to_string()),
                        created_ms: now,
                    });
                }
                let run = t.auto.as_ref()?;
                let counts = counts_of(run);
                Some(Ok((p, counts, t.clone())))
            })?
            .ok_or_else(|| format!("Tim {name} tidak ditemukan"))??;
        let (p, counts, saved) = outcome;
        match p {
            Progress::BecameStuck => {
                self.notifier.alert(&format!("Tim {name} butuh keputusan"), &format!("{item}: {}", note_for_entry.unwrap_or_default()));
                self.emit_approvals();
            }
            Progress::LeftStuck => self.emit_approvals(),
            Progress::AllDone => {
                self.emit_approvals();
                self.finish_scope(&saved).await?;
            }
            Progress::Updated => {}
        }
        Ok(json!({ "state": state, "counts": counts }))
    }

    /// All items done: the final report, `finished`, the user told, the orchestrator told.
    async fn finish_scope(self: &Arc<Self>, team: &Team) -> Result<(), String> {
        let Some(run) = team.auto.as_ref() else { return Ok(()) };
        let path = Path::new(&team.results_dir).join("laporan-akhir.md");
        let report = final_report(&team.name, run, &self.audit_at());
        std::fs::create_dir_all(&team.results_dir).and_then(|_| std::fs::write(&path, report)).map_err(|e| format!("Gagal menulis laporan akhir: {e}"))?;
        let (session, name) = (team.session.clone(), team.name.clone());
        self.mutate(|f| {
            if let Some(a) = f.teams.iter_mut().find(|t| !t.closed && t.session == session && t.name == name).and_then(|t| t.auto.as_mut()) {
                a.finished = true;
            }
        })?;
        self.notifier.alert(&format!("Tim {name} selesai"), &format!("{} butir · laporan-akhir.md", run.items.len()));
        let path = path.to_string_lossy().into_owned();
        if let Some(o) = team.members.iter().find(|m| m.role == crate::studio::personas::Role::Orchestrator && alive(m)) {
            self.send_studio(&session, &o.pane, None, &format!("Lingkup selesai. Laporan: {path}.")).await;
        }
        Ok(())
    }

    /// `retire_senior`: the orchestrator retires a senior whose context is full. The senior's
    /// pane closes; the summary path is kept for the next senior of the same persona.
    pub(crate) async fn retire_senior(self: &Arc<Self>, holder: &LeaseHolder, persona_id: &str, summary_path: &str) -> Result<Value, String> {
        let (team, caller) = self.live_member(holder).ok_or("pane ini bukan anggota tim Studio")?;
        if caller.role != crate::studio::personas::Role::Orchestrator {
            return Err("Hanya orchestrator yang boleh memensiunkan senior".into());
        }
        let label = persona(persona_id).map_or(persona_id, |p| p.label);
        let senior = team
            .members
            .iter()
            .find(|m| m.role == crate::studio::personas::Role::Senior && m.persona == persona_id && alive(m))
            .cloned()
            .ok_or_else(|| format!("{label} tidak ada di tim ini"))?;
        let has_assistant = team.members.iter().any(|m| m.role == crate::studio::personas::Role::Assistant && alive(m) && m.parent.as_deref() == Some(senior.pane.as_str()));
        if has_assistant {
            return Err(format!("{label} masih punya asisten hidup"));
        }
        let full = Path::new(&team.results_dir).join(summary_path);
        if summary_path.trim().is_empty() || !full.is_file() {
            return Err(format!("File ringkasan tidak ditemukan: {summary_path}"));
        }
        let full = full.to_string_lossy().into_owned();
        self.retire(&team.session, &senior.pane, RetireWhy::Accepted).await?;
        let (session, pane) = (team.session.clone(), senior.pane.clone());
        self.mutate(|f| {
            if let Some(m) = f.teams.iter_mut().filter(|t| !t.closed && t.session == session).flat_map(|t| t.members.iter_mut()).find(|m| m.pane == pane && m.state == MemberState::Retired) {
                m.context_path = Some(full.clone());
            }
        })?;
        Ok(json!({ "retired": true }))
    }

    /// The part of `tick` of full auto: the QA reminder and the daily digest.
    pub(crate) async fn auto_tick(self: &Arc<Self>, now: u64) {
        // QA reminders: claim the interval first, so an overlapping tick sends once.
        let due = |t: &Team, run: &AutoRun| {
            !t.closed
                && !t.paused
                && !run.finished
                && run.items.iter().any(|i| i.state == ItemState::NungguQa)
                && now.saturating_sub(run.last_qa_check_ms) >= u64::from(run.qa_check_min) * 60_000
        };
        let any_due = self.lock().teams.iter().any(|t| t.auto.as_ref().is_some_and(|r| due(t, r)));
        if any_due {
            let claimed = self.mutate(|f| {
                let mut out: Vec<(String, Option<String>, String)> = Vec::new();
                for t in f.teams.iter_mut() {
                    let Some(run) = t.auto.as_ref() else { continue };
                    if !due(t, run) {
                        continue;
                    }
                    let ids = run.items.iter().filter(|i| i.state == ItemState::NungguQa).map(|i| i.id.clone()).collect::<Vec<_>>().join(", ");
                    let orch = t.members.iter().find(|m| m.role == crate::studio::personas::Role::Orchestrator && alive(m)).map(|m| m.pane.clone());
                    out.push((t.session.clone(), orch, ids));
                    if let Some(run) = t.auto.as_mut() {
                        run.last_qa_check_ms = now;
                    }
                }
                out
            });
            match claimed {
                Ok(list) => {
                    for (session, orch, ids) in list {
                        if let Some(pane) = orch {
                            let text = format!("Pengingat cek QA perusahaan: {ids}. Cek status di tracker, laporkan dengan auto_progress (selesai bila lolos, kerja bila dikembalikan tester).");
                            self.send_studio(&session, &pane, None, &text).await;
                        }
                    }
                }
                Err(e) => eprintln!("pengingat QA: {e}"),
            }
        }
        self.daily_digest(now);
    }

    /// When the local day changed: the digest of the previous day, then `digest_day` moves.
    fn daily_digest(&self, now: u64) {
        let today = self.day_of(now);
        let old = {
            let f = self.lock();
            if f.digest_day.as_deref() == Some(today.as_str()) {
                return;
            }
            f.digest_day.clone()
        };
        // Claim the day first: a second tick must not send it again.
        match self.mutate(|f| {
            let changed = f.digest_day.as_deref() != Some(today.as_str());
            f.digest_day = Some(today.clone());
            changed
        }) {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                eprintln!("ringkasan harian: {e}");
                return;
            }
        }
        let Some(day) = old else { return };
        let mut seen: Vec<String> = Vec::new();
        let mut per_team: Vec<(String, usize, usize)> = Vec::new();
        for t in self.lock().teams.iter() {
            if seen.contains(&t.results_dir) || !Path::new(&t.results_dir).is_dir() {
                continue;
            }
            seen.push(t.results_dir.clone());
            match audit::day_counts(Path::new(&t.results_dir), &day) {
                Ok((ran, failed)) => per_team.push((t.name.clone(), ran, failed)),
                Err(e) => eprintln!("jejak {}: {e}", t.name),
            }
        }
        if let Some((title, body)) = audit::digest_text(&per_team, &day) {
            self.notifier.alert(&title, &body);
        }
    }

    fn day_of(&self, ms: u64) -> String {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
            .unwrap_or_default()
    }
}

const MAX_DIFF_LINES: usize = 60;

/// Changed lines of `new` against `old` (`-` removed, `+` added), longest common subsequence
/// by line; at most `MAX_DIFF_LINES` lines are shown.
pub(crate) fn line_diff(old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let (n, m) = (a.len(), b.len());
    // Files are capped at 64 KB; past a few thousand lines the table is skipped.
    if n.saturating_mul(m) > 4_000_000 {
        return format!("(terlalu besar untuk ditampilkan: {n} baris menjadi {m} baris)");
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push(format!("+ {}", b[j]));
            j += 1;
        } else {
            out.push(format!("- {}", a[i]));
            i += 1;
        }
    }
    if out.is_empty() {
        return "(tidak ada beda baris; mungkin hanya spasi akhir)".into();
    }
    let more = out.len().saturating_sub(MAX_DIFF_LINES);
    out.truncate(MAX_DIFF_LINES);
    if more > 0 {
        out.push(format!("... {more} baris lagi"));
    }
    out.join("\n")
}

fn counts_of(run: &AutoRun) -> Value {
    let n = |s: ItemState| run.items.iter().filter(|i| i.state == s).count();
    json!({
        "antre": n(ItemState::Antre),
        "kerja": n(ItemState::Kerja),
        "nunggu_qa": n(ItemState::NungguQa),
        "selesai": n(ItemState::Selesai),
        "buntu": n(ItemState::Buntu),
    })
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

    /// A studio message waits while the pane has not picked up the previous one (its status
    /// has not moved); cycling the status releases what is queued.
    async fn flush(f: &Fx) {
        for _ in 0..3 {
            for s in [AgentStatus::Working, AgentStatus::Idle] {
                f.panes.set("kerja", &[("w1:p1", s), ("w1:p2", s)]);
                f.svc.deliver_ready().await;
            }
        }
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

    async fn auto_team(f: &Fx) -> String {
        write_project(f, true);
        team(f).await;
        idle(f);
        let r = f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Plans, "a.md"))).await.unwrap();
        f.api.calls.lock().unwrap().clear();
        r.team.auto.unwrap().policy.makefile
    }

    async fn ask(f: &Fx, pane: &str, target: &str, args: &[&str]) -> Result<serde_json::Value, String> {
        let (out, _r, _c) = ReplySink::test_pair(1);
        let op = TeamOp::RequestApproval { target: target.into(), summary: "kirim hasil".into(), args: args.iter().map(|a| a.to_string()).collect() };
        f.svc.handle(holder(pane), op, &out).await
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn trail_lines(f: &Fx) -> Vec<AuditLine> {
        let dir = f.svc.view().teams[0].results_dir.clone();
        std::fs::read_to_string(std::path::Path::new(&dir).join(audit::AUDIT_FILE))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn auto_allowed_is_approved_now() {
        let f = fx();
        let mk = auto_team(&f).await;
        let v = ask(&f, "w1:p2", "push", &["BRANCH=fe-1"]).await.unwrap();
        assert_eq!(v["status"], "approved");
        assert_eq!(v["command"], format!("make -f {mk} push BRANCH=fe-1"));
        assert_eq!(v["expires_s"], 600);
        let lines = trail_lines(&f);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].by.as_str(), lines[0].result.as_str()), ("auto", "diizinkan"));
        assert!(f.svc.approvals().is_empty());
    }

    #[tokio::test]
    async fn not_allowed_goes_to_list() {
        let f = fx();
        auto_team(&f).await;
        let v = ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        assert_eq!(v["status"], "pending");
        let id = v["id"].as_str().unwrap().to_string();
        assert_eq!(id, "ap1");
        let events = f.events.0.lock().unwrap();
        assert!(events.iter().any(|(e, p)| e == EV_APPROVALS && p["approvals"][0]["id"] == "ap1"));
        drop(events);
        assert_eq!(f.alerts.0.lock().unwrap().len(), 1);
        let again = ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        assert_eq!(again["id"], "ap1");
        assert_eq!(f.alerts.0.lock().unwrap().len(), 1);
        assert_eq!(f.svc.approvals().len(), 1);
    }

    #[tokio::test]
    async fn manual_never_auto() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        let v = ask(&f, "w1:p2", "push", &[]).await.unwrap();
        assert_eq!(v["status"], "pending");
    }

    #[tokio::test]
    async fn decide_sends_command() {
        let f = fx();
        let mk = auto_team(&f).await;
        ask(&f, "w1:p2", "merge-release", &["TAG=v1"]).await.unwrap();
        f.svc.decide("ap1", true, None).await.unwrap();
        flush(&f).await;
        let sent = prompts(&f);
        let m = sent.iter().find(|(to, _)| to == "w1:p2").unwrap();
        assert!(m.1.starts_with("[studio from=studio persona=studio task=-] Approval ap1 untuk merge-release disetujui"), "{}", m.1);
        assert!(m.1.contains(&format!("make -f {mk} merge-release TAG=v1")), "{}", m.1);
        assert!(f.svc.approvals().is_empty());
        let h = holder("w1:p2");
        assert_eq!(f.svc.consume_grant(&h, "merge-release", &args(&["TAG=v1"]))["ok"], true);
        assert_eq!(f.svc.consume_grant(&h, "merge-release", &args(&["TAG=v1"]))["ok"], false);
        let lines = trail_lines(&f);
        assert!(lines.iter().any(|l| l.by == "user" && l.result == "diizinkan"));
        assert!(lines.iter().any(|l| l.by == "user" && l.result == "dijalankan" && l.approval.as_deref() == Some("ap1")));
    }

    #[tokio::test]
    async fn decide_deny_tells_requester() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        f.svc.decide("ap1", false, Some("belum waktunya".into())).await.unwrap();
        flush(&f).await;
        let sent = prompts(&f);
        assert!(sent.iter().any(|(to, t)| to == "w1:p2" && t.contains("Approval ap1 untuk merge-release ditolak oleh user: belum waktunya.")), "{sent:?}");
        assert_eq!(f.svc.consume_grant(&holder("w1:p2"), "merge-release", &[])["ok"], false);
        assert_eq!(f.svc.decide("ap1", true, None).await.unwrap_err(), "Approval ap1 tidak ditemukan");
    }

    #[tokio::test]
    async fn pause_revokes_grants() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "push", &[]).await.unwrap();
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        let h = holder("w1:p2");
        let v = f.svc.consume_grant(&h, "push", &[]);
        assert_eq!(v["ok"], false);
        assert!(v["reason"].as_str().unwrap().contains("dijeda"), "{v}");
        let paused = ask(&f, "w1:p2", "push", &[]).await.unwrap();
        assert_eq!(paused, json!({"status": "rejected", "reason": "Tim epic-toko dijeda"}));
        f.svc.resume("kerja", "epic-toko").await.unwrap();
        assert_eq!(f.svc.consume_grant(&h, "push", &[])["ok"], false);
    }

    #[tokio::test]
    async fn paused_team_cannot_approve() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        assert_eq!(f.svc.decide("ap1", true, None).await.unwrap_err(), "Tim epic-toko dijeda; lanjutkan dulu");
        assert_eq!(f.svc.approvals().len(), 1);
        f.svc.resume("kerja", "epic-toko").await.unwrap();
        f.svc.decide("ap1", true, None).await.unwrap();
    }

    #[tokio::test]
    async fn makefile_change_blocks_once() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "push", &[]).await.unwrap();
        std::fs::write(f.repo.path().join("ops/studio.mk"), "push:\n\t@echo lain\n").unwrap();
        let h = holder("w1:p2");
        for _ in 0..2 {
            let v = f.svc.consume_grant(&h, "push", &[]);
            assert_eq!(v["ok"], false);
            assert!(v["reason"].as_str().unwrap().contains("berubah"), "{v}");
        }
        let list = f.svc.approvals();
        assert_eq!(list.iter().filter(|a| a.kind == ApprovalKind::MakefileChanged).count(), 1);
        f.svc.decide(&list[0].id, true, None).await.unwrap();
        assert_eq!(f.svc.consume_grant(&h, "push", &[])["ok"], true);
        flush(&f).await;
        assert!(prompts(&f).iter().any(|(to, t)| to == "w1:p1" && t.contains("Makefile tim disetujui ulang.")));
    }

    #[tokio::test]
    async fn non_member_gets_no_grant() {
        let f = fx();
        auto_team(&f).await;
        let v = f.svc.consume_grant(&holder("w9:p9"), "push", &[]);
        assert_eq!(v, json!({"ok": false, "reason": "Makefile tim hanya untuk anggota tim Studio"}));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn manual_team_with_symlinked_base_works() {
        let f = fx();
        write_project(&f, true);
        let link = f.data.path().join("tautan");
        std::os::unix::fs::symlink(f.repo.path(), &link).unwrap();
        let mut r = req(&f, &["senior-fe"]);
        r.cwd = link.to_string_lossy().into_owned();
        let key = repo_key(&link).unwrap();
        let cfg = f.cfg.path().to_string_lossy().into_owned();
        set(&f, |s| {
            s.project_config_dirs.insert(key, cfg);
        });
        f.svc.create_team(r).await.unwrap();
        idle(&f);
        let v = ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        assert_eq!(v["status"], "pending");
        f.svc.decide("ap1", true, None).await.unwrap();
        assert_eq!(f.svc.consume_grant(&holder("w1:p2"), "merge-release", &[])["ok"], true);
    }

    #[tokio::test]
    async fn wrong_target_and_args() {
        let f = fx();
        auto_team(&f).await;
        let e = ask(&f, "w1:p2", "hapus", &[]).await.unwrap_err();
        assert!(e.contains("bukan tindakan keluar terdaftar"), "{e}");
        let e = ask(&f, "w1:p2", "push", &["MSG=a b"]).await.unwrap_err();
        assert!(e.contains("Nilai MSG"), "{e}");
        let e = ask(&f, "w1:p2", "push", &[]).await;
        assert!(e.is_ok());
        let (out, _r, _c) = ReplySink::test_pair(1);
        let op = TeamOp::RequestApproval { target: "push".into(), summary: " ".into(), args: vec![] };
        assert_eq!(f.svc.handle(holder("w1:p2"), op, &out).await.unwrap_err(), "Ringkasan 1 sampai 500 karakter");
        let e = ask(&f, "w9:p9", "push", &[]).await.unwrap_err();
        assert_eq!(e, "pane ini bukan anggota tim Studio");
    }

    #[tokio::test]
    async fn decide_team_and_decision() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        ask(&f, "w1:p2", "open-pr", &[]).await.unwrap();
        f.svc
            .mutate(|t| {
                t.teams[0].approvals.push(ApprovalEntry {
                    id: "ap9".into(),
                    session: "kerja".into(),
                    team: "epic-toko".into(),
                    pane: "w1:p1".into(),
                    persona: "orchestrator".into(),
                    kind: ApprovalKind::Decision,
                    target: None,
                    args: vec![],
                    summary: "pilih".into(),
                    item: None,
                    created_ms: 1,
                })
            })
            .unwrap();
        assert_eq!(f.svc.decide_team("kerja", "epic-toko", true).await.unwrap(), 2);
        assert_eq!(f.svc.decide("ap9", true, None).await.unwrap_err(), "Keputusan dijawab di pane orchestrator");
        assert_eq!(f.svc.approvals().len(), 1);
    }

    #[tokio::test]
    async fn report_action_owner_only() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "push", &[]).await.unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let rep = |ok| TeamOp::ReportAction { approval: "ap1".into(), ok, note: Some("selesai".into()) };
        let e = f.svc.handle(holder("w1:p1"), rep(true), &out).await.unwrap_err();
        assert_eq!(e, "Approval ap1 bukan milik pane ini");
        let v = f.svc.handle(holder("w1:p2"), rep(true), &out).await.unwrap();
        assert_eq!(v, json!({"logged": true}));
        let last = trail_lines(&f).pop().unwrap();
        assert_eq!((last.result.as_str(), last.note.as_deref(), last.action.as_str()), ("ok", Some("selesai"), "push"));
    }

    // ---- scope, QA reminder, retire, digest (3c task 7) ----

    async fn epic_team(f: &Fx) {
        write_project(f, true);
        team(f).await;
        idle(f);
        f.svc.set_mode("kerja", "epic-toko", TeamMode::FullAuto, Some(scope(ScopeKind::Epic, "EPIC-1"))).await.unwrap();
        f.api.calls.lock().unwrap().clear();
    }

    async fn call(f: &Fx, pane: &str, op: TeamOp) -> Result<serde_json::Value, String> {
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.handle(holder(pane), op, &out).await
    }

    fn set_items(ids: &[&str]) -> TeamOp {
        TeamOp::AutoSetItems { items: ids.iter().map(|i| crate::team::ops::ItemReq { id: i.to_string(), title: format!("judul {i}") }).collect() }
    }

    fn prog(item: &str, state: ItemState, note: Option<&str>) -> TeamOp {
        TeamOp::AutoProgress { item: item.into(), state, note: note.map(str::to_string), commit: None, pr: None, qa: None }
    }

    fn set_clock(f: &Fx, ms: u64) {
        f.now.store(ms, Ordering::SeqCst);
    }

    fn alerts(f: &Fx) -> Vec<(String, String)> {
        f.alerts.0.lock().unwrap().clone()
    }

    fn texts(f: &Fx) -> Vec<String> {
        prompts(f).into_iter().map(|p| p.1).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn scope_tools_owner_and_once() {
        let f = fx();
        epic_team(&f).await;
        let e = call(&f, "w1:p2", set_items(&["epic-1"])).await.unwrap_err();
        assert_eq!(e, "Hanya orchestrator yang mengatur lingkup");
        let e = call(&f, "w1:p2", prog("epic-1", ItemState::Kerja, None)).await.unwrap_err();
        assert_eq!(e, "Hanya orchestrator yang mengatur lingkup");
        call(&f, "w1:p1", set_items(&["epic-1", "epic-2"])).await.unwrap();
        let e = call(&f, "w1:p1", set_items(&["epic-3"])).await.unwrap_err();
        assert!(e.contains("sudah diambil"), "{e}");
        let v = call(&f, "w1:p1", prog("epic-1", ItemState::Kerja, None)).await.unwrap();
        assert_eq!(v, json!({"state": "kerja", "counts": {"antre": 1, "kerja": 1, "nunggu_qa": 0, "selesai": 0, "buntu": 0}}));
    }

    #[tokio::test(start_paused = true)]
    async fn scope_tools_need_an_auto_team() {
        let f = fx();
        team(&f).await;
        let e = call(&f, "w1:p1", set_items(&["a"])).await.unwrap_err();
        assert_eq!(e, "Tim ini tidak punya lingkup full auto");
    }

    #[tokio::test(start_paused = true)]
    async fn stuck_creates_decision() {
        let f = fx();
        epic_team(&f).await;
        call(&f, "w1:p1", set_items(&["epic-1"])).await.unwrap();
        call(&f, "w1:p1", prog("epic-1", ItemState::Buntu, Some("pakai API v1 atau v2?"))).await.unwrap();
        let a = f.svc.approvals();
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].kind, a[0].summary.as_str(), a[0].item.as_deref()), (ApprovalKind::Decision, "pakai API v1 atau v2?", Some("epic-1")));
        let al = alerts(&f);
        assert_eq!(al.len(), 1);
        assert_eq!((al[0].0.as_str(), al[0].1.as_str()), ("Tim epic-toko butuh keputusan", "epic-1: pakai API v1 atau v2?"));
        call(&f, "w1:p1", prog("epic-1", ItemState::Kerja, None)).await.unwrap();
        assert!(f.svc.approvals().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn all_done_finishes() {
        let f = fx();
        epic_team(&f).await;
        call(&f, "w1:p1", set_items(&["epic-1", "epic-2"])).await.unwrap();
        // The QA wait cannot be skipped: straight to done is refused and the team goes on.
        let e = call(&f, "w1:p1", prog("epic-1", ItemState::Selesai, None)).await.unwrap_err();
        assert!(e.contains("nunggu_qa"), "{e}");
        assert!(!f.svc.view().teams[0].auto.as_ref().unwrap().finished);
        for id in ["epic-1", "epic-2"] {
            call(&f, "w1:p1", prog(id, ItemState::NungguQa, None)).await.unwrap();
            call(&f, "w1:p1", prog(id, ItemState::Selesai, None)).await.unwrap();
        }
        let team = f.svc.view().teams[0].clone();
        assert!(team.auto.as_ref().unwrap().finished);
        let report = std::fs::read_to_string(Path::new(&team.results_dir).join("laporan-akhir.md")).unwrap();
        assert!(report.contains("| epic-1 |") && report.contains("| epic-2 |"), "{report}");
        let al = alerts(&f);
        assert_eq!((al[0].0.as_str(), al[0].1.as_str()), ("Tim epic-toko selesai", "2 butir · laporan-akhir.md"));
        let path = Path::new(&team.results_dir).join("laporan-akhir.md");
        flush(&f).await;
        assert!(texts(&f).iter().any(|t| t.contains(&format!("Lingkup selesai. Laporan: {}.", path.display()))));
        let spawn = TeamOp::SpawnAssistant { field: Some("fe".into()), kind: None, title: None, task: "x".into(), cwd: None, branch: None, timeout_s: 1 };
        let e = call(&f, "w1:p2", TeamOp::SpawnSenior { persona: "senior-be".into() }).await;
        assert!(e.is_err());
        let e = call(&f, "w1:p2", spawn).await.unwrap_err();
        assert!(e.contains("sudah selesai"), "{e}");
        let v = ask(&f, "w1:p2", "push", &[]).await.unwrap();
        assert_eq!(v["status"], "rejected");
    }

    #[tokio::test(start_paused = true)]
    async fn qa_reminder_every_interval() {
        let f = fx();
        epic_team(&f).await;
        set_clock(&f, 0);
        call(&f, "w1:p1", set_items(&["epic-1"])).await.unwrap();
        call(&f, "w1:p1", prog("epic-1", ItemState::NungguQa, None)).await.unwrap();
        let min = 60_000;
        set_clock(&f, 30 * min - 1000);
        f.svc.tick().await;
        assert!(texts(&f).is_empty());
        set_clock(&f, 30 * min);
        f.svc.tick().await;
        let t = texts(&f);
        assert_eq!(t.len(), 1, "{t:?}");
        assert!(t[0].contains("Pengingat cek QA perusahaan: epic-1"), "{}", t[0]);
        set_clock(&f, 45 * min);
        f.svc.tick().await;
        assert_eq!(texts(&f).len(), 1);
        set_clock(&f, 60 * min);
        f.svc.tick().await;
        assert_eq!(texts(&f).len(), 2);
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        f.api.calls.lock().unwrap().clear();
        set_clock(&f, 120 * min);
        f.svc.tick().await;
        assert!(texts(&f).is_empty());
    }

    fn save_summary(f: &Fx, rel: &str) -> String {
        let dir = f.svc.view().teams[0].results_dir.clone();
        let p = Path::new(&dir).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "ringkasan").unwrap();
        p.to_string_lossy().into_owned()
    }

    #[tokio::test(start_paused = true)]
    async fn retire_and_respawn_senior_with_context() {
        let f = fx();
        f.svc.create_team(req(&f, &["senior-be"])).await.unwrap();
        f.api.calls.lock().unwrap().clear();
        let op = |p: &str, s: &str| TeamOp::RetireSenior { persona: p.into(), summary_path: s.into() };
        let e = call(&f, "w1:p2", op("senior-be", "seniors/senior-be.md")).await.unwrap_err();
        assert_eq!(e, "Hanya orchestrator yang boleh memensiunkan senior");
        let e = call(&f, "w1:p1", op("senior-fe", "seniors/x.md")).await.unwrap_err();
        assert!(e.ends_with("tidak ada di tim ini"), "{e}");
        let e = call(&f, "w1:p1", op("senior-be", "seniors/senior-be.md")).await.unwrap_err();
        assert_eq!(e, "File ringkasan tidak ditemukan: seniors/senior-be.md");
        let path = save_summary(&f, "seniors/senior-be.md");
        // A live assistant of the senior blocks the retire.
        let asst = Member {
            pane: "w9:p1".into(),
            workspace_id: "w9".into(),
            persona: "be-assistant".into(),
            role: crate::studio::personas::Role::Assistant,
            field: Some("be".into()),
            parent: Some("w1:p2".into()),
            task_id: None,
            title: None,
            cwd: "/tmp".into(),
            branch: None,
            state: MemberState::Working,
            lease_ids: vec![],
            created_ms: 0,
            reported_ms: None,
            report_path: None,
            current_task: None,
            context_path: None,
        };
        f.svc.mutate(|t| t.teams[0].members.push(asst)).unwrap();
        let e = call(&f, "w1:p1", op("senior-be", "seniors/senior-be.md")).await.unwrap_err();
        assert!(e.ends_with("masih punya asisten hidup"), "{e}");
        f.svc.mutate(|t| t.teams[0].members.retain(|m| m.pane != "w9:p1")).unwrap();

        call(&f, "w1:p1", op("senior-be", "seniors/senior-be.md")).await.unwrap();
        let calls = f.api.calls.lock().unwrap().clone();
        assert!(calls.iter().any(|c| c.1 == "pane.close" && c.2["pane_id"] == "w1:p2"), "{calls:?}");
        assert!(!calls.iter().any(|c| c.1 == "workspace.close"), "the team space must stay");
        let t = f.svc.view().teams[0].clone();
        let old = t.members.iter().find(|m| m.pane == "w1:p2").unwrap();
        assert_eq!((old.state, old.context_path.as_deref()), (MemberState::Retired, Some(path.as_str())));
        assert!(t.members.iter().any(|m| m.pane == "w1:p1" && m.state != MemberState::Retired));

        f.api.reply("pane.split", Ok(json!({"type": "pane_info", "pane": {"pane_id": "w1:p4"}})));
        f.api.calls.lock().unwrap().clear();
        call(&f, "w1:p1", TeamOp::SpawnSenior { persona: "senior-be".into() }).await.unwrap();
        let calls = f.api.calls.lock().unwrap().clone();
        // The retired senior's pane is not a split target: the new one goes beside the orchestrator.
        let split = calls.iter().find(|c| c.1 == "pane.split").unwrap();
        assert_eq!(split.2["target_pane_id"], "w1:p1");
        let all = serde_json::to_string(&calls.iter().map(|c| c.2.clone()).collect::<Vec<_>>()).unwrap();
        assert!(all.contains(&format!("Ringkasan konteks sebelumnya: {path}")), "{all}");
    }

    #[tokio::test(start_paused = true)]
    async fn daily_digest_once() {
        let f = fx();
        epic_team(&f).await;
        let base = 1_800_000_000_000u64;
        set_clock(&f, base);
        let day = f.svc.day_of(base);
        let dir = f.svc.view().teams[0].results_dir.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let line = format!("{{\"at\":\"{day}T10:00:00+07:00\",\"by\":\"auto\",\"result\":\"dijalankan\"}}\n");
        std::fs::write(Path::new(&dir).join(audit::AUDIT_FILE), line.repeat(3)).unwrap();
        f.svc.mutate(|t| t.digest_day = Some(day.clone())).unwrap();
        f.svc.tick().await;
        assert!(alerts(&f).is_empty(), "same day: nothing");
        set_clock(&f, base + 36 * 3_600_000);
        f.svc.tick().await;
        let al = alerts(&f);
        assert_eq!(al.len(), 1, "{al:?}");
        assert_eq!(al[0].0, format!("Ringkasan full auto {day}"));
        assert!(al[0].1.contains("epic-toko: 3 tindakan otomatis, 0 gagal"), "{}", al[0].1);
        f.svc.tick().await;
        assert_eq!(alerts(&f).len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn restart_keeps_scope_and_pending() {
        let f = fx();
        epic_team(&f).await;
        set_clock(&f, 0);
        call(&f, "w1:p1", set_items(&["epic-1"])).await.unwrap();
        call(&f, "w1:p1", prog("epic-1", ItemState::NungguQa, None)).await.unwrap();
        let min = 60_000;
        set_clock(&f, 20 * min);
        ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        assert_eq!(f.svc.approvals().len(), 1);
        f.api.calls.lock().unwrap().clear();
        // The GUI restarts: a new service reads teams.json.
        let clock = f.now.clone();
        let svc = crate::team::service::TeamService::with_clock(
            f.data.path(),
            f.gate.clone(),
            f.api.clone(),
            f.panes.clone(),
            f.studio.clone(),
            f.events.clone(),
            f.alerts.clone(),
            Arc::new(move || clock.load(Ordering::SeqCst)),
        );
        assert_eq!(svc.approvals().len(), 1);
        assert_eq!(svc.view().teams[0].auto.as_ref().unwrap().items[0].state, ItemState::NungguQa);
        assert_eq!(svc.consume_grant(&holder("w1:p2"), "merge-release", &[])["ok"], false);
        set_clock(&f, 29 * min);
        svc.tick().await;
        assert!(texts(&f).is_empty());
        set_clock(&f, 30 * min);
        svc.tick().await;
        assert!(texts(&f).iter().any(|t| t.contains("Pengingat cek QA perusahaan: epic-1")), "{:?}", texts(&f));
    }

    // ---- 3c fix wave ----------------------------------------------------------------------

    /// I5: a team snapshot taken before `pause` / `set_mode(Manual)` cannot be used to issue a grant after.
    #[tokio::test]
    async fn stale_snapshot_cannot_issue_after_pause_or_manual() {
        let f = fx();
        auto_team(&f).await;
        let stale = f.svc.view().teams[0].clone();
        f.svc.pause("kerja", "epic-toko").await.unwrap();
        assert_eq!(f.svc.issue_auto(&stale, "w1:p2", "push", &[], 1).unwrap(), None);
        assert_eq!(f.svc.consume_grant(&holder("w1:p2"), "push", &[])["ok"], false);
        f.svc.resume("kerja", "epic-toko").await.unwrap();
        assert!(f.svc.issue_auto(&stale, "w1:p2", "push", &[], 1).unwrap().is_some());
        f.svc.set_mode("kerja", "epic-toko", TeamMode::Manual, None).await.unwrap();
        assert_eq!(f.svc.issue_auto(&stale, "w1:p2", "push", &[], 1).unwrap(), None);
        assert_eq!(f.svc.consume_grant(&holder("w1:p2"), "push", &[])["ok"], false);
    }

    /// C2: a Manual team has a snapshot from the start; STUDIO.md and the Makefile cannot be edited loose.
    #[tokio::test]
    async fn manual_team_has_snapshot_and_compares_makefile() {
        let f = fx();
        write_project(&f, true);
        team(&f).await;
        let t = f.svc.view().teams[0].clone();
        assert_eq!(t.mode, TeamMode::Manual);
        assert!(t.auto.is_none());
        let p = t.policy.clone().expect("snapshot di mode Manual");
        assert!(p.makefile.ends_with("ops/studio.mk"), "{p:?}");
        assert_eq!(p.makefile_text, "push:\n\t@true\n");
        assert!(p.patterns.contains(&"git push".to_string()));
        // STUDIO.md loses auto.makefile: the snapshot still names the Makefile.
        std::fs::write(f.repo.path().join("STUDIO.md"), "---\nversion: 1\n---\n").unwrap();
        assert_eq!(ask(&f, "w1:p2", "push", &[]).await.unwrap()["status"], "pending");
        let id = f.svc.approvals()[0].id.clone();
        f.svc.decide(&id, true, None).await.unwrap();
        let h = holder("w1:p2");
        assert_eq!(f.svc.consume_grant(&h, "push", &[])["ok"], true);
        // The Makefile text changes: a Manual team now needs it re-approved too.
        ask(&f, "w1:p2", "push", &[]).await.unwrap();
        let id = f.svc.approvals()[0].id.clone();
        f.svc.decide(&id, true, None).await.unwrap();
        std::fs::write(f.repo.path().join("ops/studio.mk"), "push:\n\t@echo lain\n").unwrap();
        let v = f.svc.consume_grant(&h, "push", &[]);
        assert_eq!(v["ok"], false);
        assert!(v["reason"].as_str().unwrap().contains("berubah"), "{v}");
        let entry = f.svc.approvals().into_iter().find(|a| a.kind == ApprovalKind::MakefileChanged).expect("entri Makefile");
        // I6: the entry carries the diff.
        assert!(entry.summary.contains("+ \t@echo lain") && entry.summary.contains("- \t@true"), "{}", entry.summary);
        f.svc.decide(&entry.id, true, None).await.unwrap();
        assert_eq!(f.svc.view().teams[0].policy.as_ref().unwrap().makefile_text, "push:\n\t@echo lain\n");
    }

    /// I6: "Setujui semua" leaves the Makefile change for its own click.
    #[tokio::test]
    async fn decide_team_skips_makefile_change() {
        let f = fx();
        auto_team(&f).await;
        ask(&f, "w1:p2", "merge-release", &[]).await.unwrap();
        std::fs::write(f.repo.path().join("ops/studio.mk"), "push:\n\t@echo lain\n").unwrap();
        assert_eq!(f.svc.consume_grant(&holder("w1:p2"), "push", &[])["ok"], false);
        assert_eq!(f.svc.approvals().len(), 2);
        assert_eq!(f.svc.decide_team("kerja", "epic-toko", true).await.unwrap(), 1);
        let left = f.svc.approvals();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, ApprovalKind::MakefileChanged);
        assert_eq!(f.svc.view().teams[0].auto.as_ref().unwrap().policy.makefile_text, "push:\n\t@true\n");
    }

    #[test]
    fn line_diff_shows_changed_lines_only() {
        assert_eq!(line_diff("a\nb\nc", "a\nx\nc"), "+ x\n- b");
        assert_eq!(line_diff("a", "a"), "(tidak ada beda baris; mungkin hanya spasi akhir)");
        let many: String = (0..100).map(|i| format!("l{i}\n")).collect();
        let d = line_diff("", &many);
        assert_eq!(d.lines().count(), MAX_DIFF_LINES + 1);
        assert!(d.ends_with("... 40 baris lagi"), "{d}");
    }
}
