//! The end of an assistant's life: it reports (`report_task`), its senior accepts it
//! (`retire_assistant`), or a timer, a dead pane or a closed team retires it.

use super::messages::Queued;
use super::model::*;
use super::service::TeamService;
use crate::control::ReplySink;
use crate::gate::GateName;
use crate::gate::lease::LeaseHolder;
use crate::memory::Sample;
use crate::studio::personas::{Role, persona};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::watch;
use tokio::task::JoinHandle;

const MAX_SUMMARY_LINES: usize = 15;
const MAX_SUMMARY_CHARS: usize = 1500;

pub use crate::gate::lease::PANE_GONE_GRACE_MS;

/// Why an assistant is retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetireWhy {
    /// The owning senior took the report.
    Accepted,
    /// The report waited `AUTO_RETIRE_MS` without a review: the senior and the user are told.
    Auto,
}

fn is_alive(m: &Member) -> bool {
    !matches!(m.state, MemberState::Retired | MemberState::Failed)
}

impl TeamService {
    /// The assistant `holder` reports its task: browser, heavy and account leases go (the
    /// `assistant:*` slots stay), the member waits for review and the senior is told.
    pub(super) async fn report_task(self: &Arc<Self>, holder: &LeaseHolder, status: &str, summary: &str, report_path: &str) -> Result<Value, String> {
        let (team, me) = {
            let f = self.lock();
            let (t, m) = f.member(&holder.session, &holder.pane).ok_or("pane ini bukan anggota tim Studio")?;
            (t.clone(), m.clone())
        };
        if me.role != Role::Assistant {
            return Err("Hanya asisten yang melapor dengan report_task".into());
        }
        if !matches!(status, "selesai" | "gagal" | "butuh_keputusan") {
            return Err("Status harus selesai, gagal, atau butuh_keputusan".into());
        }
        if summary.lines().count() > MAX_SUMMARY_LINES || summary.chars().count() > MAX_SUMMARY_CHARS {
            return Err("Ringkasan maks 15 baris; detail ke file laporan".into());
        }
        let task_dir = Path::new(&team.results_dir).join("tasks").join(me.task_id.as_deref().unwrap_or_default());
        let path = task_dir.join(report_path);
        if !path.is_file() {
            return Err(format!("File laporan tidak ditemukan: {report_path}"));
        }
        let path = path.to_string_lossy().into_owned();

        let released = self.gate.release_holder(holder, false);
        let (session, pane) = (holder.session.as_str(), holder.pane.as_str());
        let now = (self.clock)();
        self.mutate(|f| {
            if let Some((t, i)) = f.member_mut(session, pane) {
                t.members[i].state = MemberState::Review;
                t.members[i].reported_ms = Some(now);
                t.members[i].report_path = Some(path.clone());
            }
        })?;

        if let Some(senior) = me.parent.as_deref() {
            let body = format!("laporan {status}: {summary} (detail: {path})");
            let item = Queued {
                text: envelope(&me.pane, &me.persona, me.task_id.as_deref(), &body),
                from: me.pane.clone(),
                to: senior.to_string(),
                direction: "laporan",
                task: me.task_id.clone(),
                body,
            };
            let _one_decision = self.outbox_lock.lock().await;
            if let Err(e) = self.push(session, item).await {
                eprintln!("laporan ke {senior}: {e}");
            }
        }
        Ok(json!({ "reported": true, "released": released }))
    }

    /// The owning senior retires `pane` (an assistant of its own).
    pub(super) async fn retire_assistant(self: &Arc<Self>, holder: &LeaseHolder, pane: &str) -> Result<Value, String> {
        const NOT_OWNER: &str = "Hanya senior pemilik yang boleh memensiunkan asisten ini";
        let (caller, target) = {
            let f = self.lock();
            let (t, caller) = f.member(&holder.session, &holder.pane).ok_or("pane ini bukan anggota tim Studio")?;
            if caller.role != Role::Senior {
                return Err(NOT_OWNER.into());
            }
            let target = t.members.iter().find(|m| m.pane == pane && m.role == Role::Assistant && m.state != MemberState::Retired).cloned();
            (caller.clone(), target.ok_or_else(|| format!("Asisten {pane} tidak ditemukan"))?)
        };
        if target.parent.as_deref() != Some(caller.pane.as_str()) {
            return Err(NOT_OWNER.into());
        }
        self.retire(&holder.session, pane, RetireWhy::Accepted).await?;
        Ok(json!({ "retired": true }))
    }

    /// Frees everything the assistant holds (its `assistant:*` slots too), closes its space
    /// and marks it `Retired`. Its worktree and branch stay.
    pub(crate) async fn retire(self: &Arc<Self>, session: &str, pane: &str, why: RetireWhy) -> Result<(), String> {
        // Claim the member first, atomically: an overlapping retire (or a stale auto retire
        // after the senior accepted) finds it gone and returns.
        let claimed = self.mutate(|f| {
            let (t, i) = f.member_mut(session, pane)?;
            let m = &mut t.members[i];
            let role_ok = match m.role {
                Role::Assistant => true,
                // A senior only goes when the orchestrator accepts its summary.
                Role::Senior => why == RetireWhy::Accepted,
                _ => false,
            };
            if !role_ok || (why == RetireWhy::Auto && m.state != MemberState::Review) {
                return None;
            }
            let before = m.state;
            m.state = MemberState::Retired;
            Some((t.name.clone(), m.clone(), before))
        })?;
        let Some((team, me, before)) = claimed else {
            return Ok(());
        };
        // A senior shares the team space: only its pane closes. An assistant has a space of its own.
        let closed = if me.role == Role::Senior {
            match self.api.call(session, "pane.close", json!({ "pane_id": me.pane })).await {
                Ok(_) => Ok(()),
                Err(e) if e.contains("not_found") => Ok(()),
                Err(e) => Err(e),
            }
        } else {
            self.close_space(session, &me.workspace_id).await
        };
        if let Err(e) = closed {
            // The agent may still run: keep it tracked, with its slots, and let the caller retry.
            let _ = self.mutate(|f| {
                if let Some(m) = f.teams.iter_mut().filter(|t| !t.closed && t.session == session).flat_map(|t| t.members.iter_mut()).find(|m| m.pane == pane && m.state == MemberState::Retired) {
                    m.state = before;
                }
            });
            eprintln!("pensiun {pane}: {e}");
            let what = if me.role == Role::Senior { "pane senior" } else { "space asisten" };
            return Err(format!("Gagal menutup {what} {pane}: {e}"));
        }
        self.gate.release_holder(&LeaseHolder { session: session.to_string(), pane: pane.to_string() }, true);
        if why == RetireWhy::Auto {
            let task = me.task_id.as_deref().unwrap_or("-");
            let path = me.report_path.as_deref().unwrap_or("-");
            if let Some(senior) = me.parent.as_deref() {
                let note = format!("Asisten {task} dipensiunkan otomatis: laporan tidak di-review 30 menit. Laporan: {path}");
                self.send_studio(session, senior, me.task_id.as_deref(), &note).await;
            }
            self.notifier.alert("Asisten dipensiunkan otomatis", &format!("{team} · {task}"));
        }
        Ok(())
    }

    /// Checks every live team: reports nobody reviewed for `AUTO_RETIRE_MS` are retired, and
    /// members whose pane left the view of an attached session are marked `Failed`. Runs on
    /// each memory sample and pane change; a session that is not attached is left alone.
    pub async fn tick(self: &Arc<Self>) {
        let now = (self.clock)();
        let members: Vec<(String, String, Member)> = {
            let f = self.lock();
            f.live().flat_map(|t| t.members.iter().filter(|m| is_alive(m)).map(|m| (t.session.clone(), t.name.clone(), m.clone()))).collect()
        };
        let mut views: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
        let mut gone: Vec<(String, String)> = Vec::new();
        for (session, team, m) in &members {
            if now.saturating_sub(m.created_ms) < PANE_GONE_GRACE_MS {
                continue;
            }
            let view = views.entry(session.clone()).or_insert_with(|| self.panes.panes(session).map(|l| l.into_iter().map(|(p, _)| p).collect()));
            if view.as_ref().is_some_and(|ids| !ids.contains(&m.pane)) {
                gone.push((session.clone(), m.pane.clone()));
                self.pane_died(session, team, m).await;
            }
        }
        for (session, _, m) in &members {
            let due = m.role == Role::Assistant
                && m.state == MemberState::Review
                && m.reported_ms.is_some_and(|r| now.saturating_sub(r) >= AUTO_RETIRE_MS)
                && !gone.contains(&(session.clone(), m.pane.clone()));
            if due {
                let _ = self.retire(session, &m.pane, RetireWhy::Auto).await;
            }
        }
        self.auto_tick(now).await;
    }

    /// `m`'s pane is gone: mark it `Failed` (once), free its leases and tell who must know.
    async fn pane_died(self: &Arc<Self>, session: &str, team: &str, m: &Member) {
        let flipped = self.mutate(|f| match f.member_mut(session, &m.pane) {
            Some((t, i)) if is_alive(&t.members[i]) => {
                t.members[i].state = MemberState::Failed;
                true
            }
            _ => false,
        });
        match flipped {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                eprintln!("pane mati {}: {e}", m.pane);
                return;
            }
        }
        self.gate.release_holder(&LeaseHolder { session: session.to_string(), pane: m.pane.clone() }, true);
        if m.role == Role::Assistant {
            if let Some(senior) = m.parent.as_deref() {
                let note = format!("Asisten {} berhenti sendiri; ditandai gagal.", m.task_id.as_deref().unwrap_or("-"));
                self.send_studio(session, senior, m.task_id.as_deref(), &note).await;
            }
            return;
        }
        let label = persona(&m.persona).map_or(m.persona.as_str(), |p| p.label);
        self.notifier.alert("Pane tim berhenti", &format!("{team} · {label}"));
        let orchestrator = self.lock().member(session, &m.pane).and_then(|(t, _)| t.members.iter().find(|o| o.role == Role::Orchestrator && is_alive(o)).map(|o| o.pane.clone()));
        if let Some(orch) = orchestrator {
            self.send_studio(session, &orch, None, &format!("{label} ({}) berhenti sendiri; ditandai gagal.", m.pane)).await;
        }
    }

    /// Takes the `assistant:*` slots of every live assistant again after a GUI restart (leases
    /// are not on disk). Best effort, one second each: a slot that is not free is accepted
    /// over the limit until someone retires.
    pub async fn reconcile(self: &Arc<Self>) {
        let assistants: Vec<(String, Member)> = {
            let f = self.lock();
            f.live().flat_map(|t| t.members.iter().filter(|m| m.role == Role::Assistant && is_alive(m)).map(|m| (t.session.clone(), m.clone()))).collect()
        };
        for (session, m) in assistants {
            let holder = LeaseHolder { session: session.clone(), pane: m.pane.clone() };
            let Some(field) = m.field.as_deref() else { continue };
            let gates = [GateName::assistant(field), GateName::parse(crate::studio::settings::TOTAL_GATE)];
            let (out, _replies, _hang_up) = ReplySink::detached(0);
            let mut ids = Vec::new();
            for gate in gates {
                let taken = match gate {
                    Ok(g) => self.gate.lease_slot(g, None, holder.clone(), 1, &out).await,
                    Err(e) => Err(e),
                };
                match taken {
                    Ok(l) => ids.push(l.id),
                    Err(e) => eprintln!("slot asisten {} setelah restart: {e}", m.pane),
                }
            }
            let saved = self.mutate(|f| {
                if let Some((t, i)) = f.member_mut(&session, &m.pane) {
                    t.members[i].lease_ids = ids.clone();
                }
            });
            if let Err(e) = saved {
                eprintln!("{e}");
            }
        }
    }

    /// Runs `deliver_ready` then `tick` on every memory sample and pane change (no timer of
    /// its own).
    pub fn spawn_watch(self: &Arc<Self>, mut sample: watch::Receiver<Sample>) -> JoinHandle<()> {
        let svc = self.clone();
        let mut changes = self.panes.changes();
        tokio::spawn(async move {
            loop {
                let closed = tokio::select! {
                    r = sample.changed() => r.is_err(),
                    r = changes.changed() => r.is_err(),
                };
                if closed {
                    break;
                }
                svc.deliver_ready().await;
                svc.tick().await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ReplySink;
    use crate::gate::GateName;
    use crate::memory::limits::Limits;
    use crate::model::AgentStatus;
    use crate::queue::scheduler::PaneSource;
    use crate::team::ops::TeamOp;
    use crate::team::service::tests::{Fx, fx_with, req};

    fn holder(pane: &str) -> LeaseHolder {
        LeaseHolder { session: "kerja".into(), pane: pane.into() }
    }

    fn report(status: &str, summary: &str, path: &str) -> TeamOp {
        TeamOp::ReportTask { status: status.into(), summary: summary.into(), report_path: path.into() }
    }

    /// Team with orchestrator w1:p1, senior-fe w1:p2, senior-be w1:p3 and a fe assistant w9:p1 (task fe-1).
    async fn team_with_assistant() -> Fx {
        let limits = Limits {
            gate_slots: [("assistant:fe".to_string(), 1), ("assistant:total".to_string(), 2)].into(),
            ..Default::default()
        };
        let f = fx_with(limits);
        f.svc.create_team(req(&f, &["senior-fe", "senior-be"])).await.unwrap();
        f.api.set("workspace.create", Ok(json!({"workspace": {"workspace_id": "w9"}, "root_pane": {"pane_id": "w9:p1"}})));
        let (out, _r, _c) = ReplySink::test_pair(1);
        let op = TeamOp::SpawnAssistant { field: None, kind: None, title: None, task: "rapikan".into(), cwd: None, branch: None, timeout_s: 5 };
        let v = f.svc.handle(holder("w1:p2"), op, &out).await.unwrap();
        assert_eq!(v["spawned"], true, "{v}");
        f.api.calls.lock().unwrap().clear();
        f
    }

    fn write_report(f: &Fx, name: &str) -> String {
        let dir = f.svc.view().teams[0].results_dir.clone();
        let dir = std::path::Path::new(&dir).join("tasks").join("fe-1");
        std::fs::write(dir.join(name), "isi laporan").unwrap();
        name.to_string()
    }

    fn assistant(f: &Fx) -> Member {
        f.svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap()
    }

    fn prompts(f: &Fx) -> Vec<String> {
        f.api.calls.lock().unwrap().iter().filter(|c| c.1 == "agent.prompt").map(|c| c.2["text"].as_str().unwrap().to_string()).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn report_releases_browser_and_accounts_keeps_assistant_slot() {
        let f = team_with_assistant().await;
        std::fs::write(f.data.path().join(crate::gate::accounts::POOLS_FILE), r#"{"pools":{"admin":["ADMIN1"]}}"#).unwrap();
        let a = holder("w9:p1");
        let (out, _r, _c) = ReplySink::test_pair(2);
        f.gate.lease_slot(GateName::browser(), None, a.clone(), 5, &out).await.unwrap();
        f.gate.lease_accounts(vec!["admin".into()], a.clone(), 5, &out).await.unwrap();
        f.panes.set("kerja", &[("w1:p2", AgentStatus::Idle)]);
        let file = write_report(&f, "laporan.md");
        let v = f.svc.handle(a.clone(), report("selesai", "tombol dirapikan", &file), &out).await.unwrap();
        assert_eq!(v, json!({"reported": true, "released": 2}));
        let left: Vec<String> = f.gate.holder_leases(&a).iter().map(|l| format!("{:?}", l.kind)).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(left.iter().all(|k| k.contains("assistant:")), "{left:?}");
        let m = assistant(&f);
        assert_eq!(m.state, MemberState::Review);
        assert_eq!(m.reported_ms, Some(1000));
        assert!(m.report_path.as_deref().unwrap().ends_with("tasks/fe-1/laporan.md"), "{m:?}");
        let sent = prompts(&f);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].starts_with("[studio from=w9:p1 persona=fe-assistant task=fe-1] laporan selesai: tombol dirapikan (detail: "), "{}", sent[0]);
        let calls = f.api.calls.lock().unwrap().clone();
        assert_eq!(calls.iter().find(|c| c.1 == "agent.prompt").unwrap().2["target"], "w1:p2");
        let ev = f.events.0.lock().unwrap().iter().find(|(e, _)| e == EV_TEAM_MESSAGE).cloned().unwrap();
        assert_eq!(ev.1["direction"], "laporan");
    }

    #[tokio::test(start_paused = true)]
    async fn laporan_keeps_current_task() {
        let f = team_with_assistant().await;
        f.svc.mutate(|file| file.teams[0].members.iter_mut().find(|m| m.pane == "w1:p2").unwrap().current_task = Some("fe-1 · lama".into())).unwrap();
        f.panes.set("kerja", &[("w1:p2", AgentStatus::Idle)]);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let file = write_report(&f, "laporan.md");
        f.svc.handle(holder("w9:p1"), report("selesai", "beres", &file), &out).await.unwrap();
        let senior = f.svc.view().teams[0].members.iter().find(|m| m.pane == "w1:p2").cloned().unwrap();
        assert_eq!(senior.current_task.as_deref(), Some("fe-1 · lama"));
    }

    #[tokio::test(start_paused = true)]
    async fn report_validation() {
        let f = team_with_assistant().await;
        let (out, _r, _c) = ReplySink::test_pair(1);
        let e = f.svc.handle(holder("w1:p2"), report("selesai", "x", "a.md"), &out).await.unwrap_err();
        assert_eq!(e, "Hanya asisten yang melapor dengan report_task");
        let a = holder("w9:p1");
        let file = write_report(&f, "ok.md");
        let e = f.svc.handle(a.clone(), report("ok", "x", &file), &out).await.unwrap_err();
        assert_eq!(e, "Status harus selesai, gagal, atau butuh_keputusan");
        let long = vec!["baris"; 16].join("\n");
        let e = f.svc.handle(a.clone(), report("selesai", &long, &file), &out).await.unwrap_err();
        assert_eq!(e, "Ringkasan maks 15 baris; detail ke file laporan");
        let e = f.svc.handle(a.clone(), report("selesai", &"a".repeat(1501), &file), &out).await.unwrap_err();
        assert_eq!(e, "Ringkasan maks 15 baris; detail ke file laporan");
        let e = f.svc.handle(a.clone(), report("selesai", "x", "tidak-ada.md"), &out).await.unwrap_err();
        assert_eq!(e, "File laporan tidak ditemukan: tidak-ada.md");
        // Nothing changed: still working, nothing sent, no lease freed.
        assert_eq!(assistant(&f).state, MemberState::Working);
        assert!(prompts(&f).is_empty());
        assert_eq!(f.gate.holder_leases(&a).len(), 2);
        // 15 lines and an absolute path are fine.
        let abs = std::path::Path::new(&f.svc.view().teams[0].results_dir).join("tasks/fe-1").join(&file).to_string_lossy().into_owned();
        let fifteen = vec!["baris"; 15].join("\n");
        f.svc.handle(a, report("butuh_keputusan", &fifteen, &abs), &out).await.unwrap();
        assert_eq!(assistant(&f).state, MemberState::Review);
    }

    #[tokio::test(start_paused = true)]
    async fn retire_only_by_owner() {
        let f = team_with_assistant().await;
        let (out, _r, _c) = ReplySink::test_pair(1);
        let retire = || TeamOp::RetireAssistant { pane: "w9:p1".into() };
        let owner_only = "Hanya senior pemilik yang boleh memensiunkan asisten ini";
        assert_eq!(f.svc.handle(holder("w1:p3"), retire(), &out).await.unwrap_err(), owner_only);
        assert_eq!(f.svc.handle(holder("w1:p1"), retire(), &out).await.unwrap_err(), owner_only);
        assert_eq!(assistant(&f).state, MemberState::Working);
        assert_eq!(f.gate.holder_leases(&holder("w9:p1")).len(), 2);
        let e = f.svc.handle(holder("w1:p2"), TeamOp::RetireAssistant { pane: "w9:p9".into() }, &out).await.unwrap_err();
        assert_eq!(e, "Asisten w9:p9 tidak ditemukan");

        let v = f.svc.handle(holder("w1:p2"), retire(), &out).await.unwrap();
        assert_eq!(v, json!({"retired": true}));
        let calls = f.api.calls.lock().unwrap().clone();
        let closes: Vec<_> = calls.iter().filter(|c| c.1 == "workspace.close").map(|c| c.2["workspace_id"].as_str().unwrap().to_string()).collect();
        assert_eq!(closes, ["w9"]);
        assert!(calls.iter().all(|c| c.1 != "worktree.remove"));
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
        let m = f.svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap();
        assert_eq!(m.state, MemberState::Retired);
        let events = f.events.0.lock().unwrap().iter().filter(|(e, _)| e == EV_TEAMS).count();
        assert!(events >= 1);
        // Retired: no longer found.
        let e = f.svc.handle(holder("w1:p2"), retire(), &out).await.unwrap_err();
        assert_eq!(e, "Asisten w9:p1 tidak ditemukan");
    }

    #[tokio::test(start_paused = true)]
    async fn retire_keeps_recorded_branch() {
        let f = team_with_assistant().await;
        f.svc.mutate(|file| file.teams[0].members.iter_mut().find(|m| m.pane == "w9:p1").unwrap().branch = Some("fe-1-x".into())).unwrap();
        f.svc.retire("kerja", "w9:p1", RetireWhy::Accepted).await.unwrap();
        let m = f.svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap();
        assert_eq!((m.state, m.branch.as_deref()), (MemberState::Retired, Some("fe-1-x")));
    }

    #[tokio::test(start_paused = true)]
    async fn report_again_after_revision() {
        let f = team_with_assistant().await;
        let a = holder("w9:p1");
        let (out, _r, _c) = ReplySink::test_pair(1);
        let file = write_report(&f, "laporan.md");
        f.svc.handle(a.clone(), report("selesai", "satu", &file), &out).await.unwrap();
        f.svc.mutate(|file| {
            let m = file.teams[0].members.iter_mut().find(|m| m.pane == "w9:p1").unwrap();
            m.state = MemberState::Revision;
            m.reported_ms = None;
        }).unwrap();
        f.svc.handle(a, report("selesai", "dua", &file), &out).await.unwrap();
        let m = assistant(&f);
        assert_eq!((m.state, m.reported_ms), (MemberState::Review, Some(1000)));
    }

    const MIN: u64 = 60_000;

    fn set_now(f: &Fx, ms: u64) {
        f.now.store(ms, std::sync::atomic::Ordering::SeqCst);
    }

    /// Every member's pane in view and idle, except those in `missing`.
    fn panes_except(f: &Fx, missing: &[&str]) {
        let all = ["w1:p1", "w1:p2", "w1:p3", "w9:p1"];
        let list: Vec<(&str, AgentStatus)> = all.iter().filter(|p| !missing.contains(p)).map(|p| (*p, AgentStatus::Idle)).collect();
        f.panes.set("kerja", &list);
    }

    /// The fe assistant reported at t=1000 (the clock start): `Review`, senior w1:p2 idle.
    async fn reported() -> Fx {
        let f = team_with_assistant().await;
        panes_except(&f, &[]);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let file = write_report(&f, "laporan.md");
        f.svc.handle(holder("w9:p1"), report("selesai", "beres", &file), &out).await.unwrap();
        f.api.calls.lock().unwrap().clear();
        f
    }

    fn alerts(f: &Fx) -> Vec<(String, String)> {
        f.alerts.0.lock().unwrap().clone()
    }

    #[tokio::test(start_paused = true)]
    async fn auto_retire_after_30_minutes() {
        let f = reported().await;
        set_now(&f, 1000 + AUTO_RETIRE_MS - 1000);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Review);
        assert!(prompts(&f).is_empty());
        assert!(alerts(&f).is_empty());
        set_now(&f, 1000 + AUTO_RETIRE_MS);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Retired);
        let sent = prompts(&f);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("Asisten fe-1 dipensiunkan otomatis: laporan tidak di-review 30 menit. Laporan: "), "{}", sent[0]);
        assert!(sent[0].contains("tasks/fe-1/laporan.md"), "{}", sent[0]);
        assert_eq!(alerts(&f), [("Asisten dipensiunkan otomatis".to_string(), "epic-toko · fe-1".to_string())]);
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
        // Retired: a later tick does nothing more.
        set_now(&f, 1000 + 40 * MIN);
        f.svc.tick().await;
        assert_eq!(prompts(&f).len(), 1);
        assert_eq!(alerts(&f).len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn revision_stops_timer() {
        let f = reported().await;
        let (out, _r, _c) = ReplySink::test_pair(2);
        f.svc.handle(holder("w1:p2"), TeamOp::SendMessage { to: "w9:p1".into(), text: "perbaiki".into(), task: None }, &out).await.unwrap();
        assert_eq!(assistant(&f).state, MemberState::Revision);
        f.api.calls.lock().unwrap().clear();
        set_now(&f, 1000 + 31 * MIN);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Revision);
        assert!(prompts(&f).is_empty());
        assert!(alerts(&f).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn dead_after_report_is_reported_once() {
        let f = reported().await;
        set_now(&f, 1000 + MIN);
        panes_except(&f, &["w9:p1"]);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Failed);
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
        let sent = prompts(&f);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].ends_with("Asisten fe-1 berhenti sendiri; ditandai gagal."), "{}", sent[0]);
        assert!(alerts(&f).is_empty());
        // Past the 30 minutes: nothing more, the auto retire does not apply to a failed one.
        set_now(&f, 1000 + 31 * MIN);
        f.svc.tick().await;
        f.svc.tick().await;
        assert_eq!(prompts(&f).len(), 1);
        assert!(alerts(&f).is_empty());
        assert_eq!(assistant(&f).state, MemberState::Failed);
    }

    #[tokio::test(start_paused = true)]
    async fn dead_senior_alerts_and_tells_orchestrator() {
        let f = reported().await;
        set_now(&f, 1000 + MIN);
        panes_except(&f, &["w1:p2"]);
        f.svc.tick().await;
        let m = f.svc.view().teams[0].members.iter().find(|m| m.pane == "w1:p2").cloned().unwrap();
        assert_eq!(m.state, MemberState::Failed);
        assert_eq!(alerts(&f), [("Pane tim berhenti".to_string(), "epic-toko · Senior FE".to_string())]);
        let calls = f.api.calls.lock().unwrap().clone();
        let to_orch: Vec<_> = calls.iter().filter(|c| c.1 == "agent.prompt" && c.2["target"] == "w1:p1").collect();
        assert_eq!(to_orch.len(), 1, "{calls:?}");
        assert!(to_orch[0].2["text"].as_str().unwrap().contains("Senior FE (w1:p2) berhenti sendiri"));
    }

    #[tokio::test(start_paused = true)]
    async fn pane_gone_after_grace() {
        let f = reported().await;
        // The assistant is new in the team's view: not listed yet, 10 s after creation.
        f.svc.mutate(|file| file.teams[0].members.iter_mut().find(|m| m.pane == "w9:p1").unwrap().created_ms = 1000).unwrap();
        panes_except(&f, &["w9:p1"]);
        set_now(&f, 1000 + 10_000);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Review);
        set_now(&f, 1000 + PANE_GONE_GRACE_MS);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Failed);
    }

    #[tokio::test(start_paused = true)]
    async fn new_pane_survives_grace() {
        let f = team_with_assistant().await;
        panes_except(&f, &["w9:p1"]);
        set_now(&f, 1000 + 10_000);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Working);
    }

    #[tokio::test(start_paused = true)]
    async fn unattached_session_untouched() {
        let f = team_with_assistant().await;
        // The team's session was never attached: no pane list at all.
        assert!(f.panes.panes("kerja").is_none());
        set_now(&f, 1000 + 5 * MIN);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Working);
        assert!(f.svc.view().teams[0].members.iter().all(|m| m.state == MemberState::Working));
        assert!(f.gate.holder_leases(&holder("w9:p1")).len() == 2);
    }

    #[tokio::test(start_paused = true)]
    async fn restart_restores_teams_and_timers() {
        let f = reported().await;
        // The GUI restarts 20 minutes later: leases are gone, teams.json stays.
        f.gate.release_holder(&holder("w9:p1"), true);
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
        set_now(&f, 1000 + 20 * MIN);
        let clock = f.now.clone();
        let svc = TeamService::with_clock(
            f.data.path(),
            f.gate.clone(),
            f.api.clone(),
            f.panes.clone(),
            f.studio.clone(),
            f.events.clone(),
            f.alerts.clone(),
            Arc::new(move || clock.load(std::sync::atomic::Ordering::SeqCst)),
        );
        let m = svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap();
        assert_eq!((m.state, m.reported_ms), (MemberState::Review, Some(1000)));
        svc.reconcile().await;
        let held: Vec<String> = f.gate.holder_leases(&holder("w9:p1")).iter().map(|l| format!("{:?}", l.kind)).collect();
        assert_eq!(held.len(), 2, "{held:?}");
        assert!(held.iter().any(|k| k.contains("assistant:fe")) && held.iter().any(|k| k.contains("assistant:total")), "{held:?}");
        let m = svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap();
        assert_eq!(m.lease_ids.len(), 2);
        // 10 minutes after the restart is 30 since the report: 9:59 does nothing, 10:00 retires.
        set_now(&f, 1000 + 30 * MIN - 1000);
        svc.tick().await;
        assert_eq!(svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").unwrap().state, MemberState::Review);
        set_now(&f, 1000 + 30 * MIN);
        svc.tick().await;
        let m = svc.view().teams[0].members.iter().find(|m| m.pane == "w9:p1").cloned().unwrap();
        assert_eq!(m.state, MemberState::Retired);
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn reconcile_leaves_full_slot_alone() {
        let f = reported().await;
        f.gate.release_holder(&holder("w9:p1"), true);
        // Someone else already holds the only `assistant:fe` slot.
        let (out, _r, _c) = ReplySink::test_pair(3);
        f.gate.lease_slot(GateName::assistant("fe").unwrap(), None, holder("w1:p2"), 5, &out).await.unwrap();
        f.svc.reconcile().await;
        let held: Vec<String> = f.gate.holder_leases(&holder("w9:p1")).iter().map(|l| format!("{:?}", l.kind)).collect();
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(held[0].contains("assistant:total"), "{held:?}");
        assert_eq!(assistant(&f).state, MemberState::Review);
    }

    #[tokio::test(start_paused = true)]
    async fn watch_delivers_and_ticks_on_pane_change() {
        let f = team_with_assistant().await;
        // The senior is busy: the report waits in the outbox.
        f.panes.set("kerja", &[("w1:p1", AgentStatus::Idle), ("w1:p2", AgentStatus::Working), ("w9:p1", AgentStatus::Idle)]);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let file = write_report(&f, "laporan.md");
        f.svc.handle(holder("w9:p1"), report("selesai", "beres", &file), &out).await.unwrap();
        assert!(prompts(&f).is_empty());
        let (_tx, rx) = tokio::sync::watch::channel(crate::memory::Sample::default());
        let task = f.svc.spawn_watch(rx);
        tokio::task::yield_now().await;
        f.panes.set("kerja", &[("w1:p1", AgentStatus::Idle), ("w1:p2", AgentStatus::Idle), ("w9:p1", AgentStatus::Idle)]);
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        assert_eq!(prompts(&f).len(), 1, "{:?}", prompts(&f));
        task.abort();
    }

    fn close_count(f: &Fx) -> usize {
        f.api.count("workspace.close")
    }

    #[tokio::test(start_paused = true)]
    async fn auto_retire_skips_a_member_not_in_review() {
        let f = team_with_assistant().await;
        f.svc.retire("kerja", "w9:p1", RetireWhy::Auto).await.unwrap();
        assert_eq!(assistant(&f).state, MemberState::Working);
        assert_eq!(close_count(&f), 0);
        assert_eq!(f.gate.holder_leases(&holder("w9:p1")).len(), 2);
        assert!(alerts(&f).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn overlapping_retires_notify_and_close_once() {
        let f = reported().await;
        // The report prompt holds the senior back for a moment; let the hold lapse so the
        // auto retire note is typed at once instead of queued.
        set_now(&f, 1000 + AUTO_RETIRE_MS);
        let (a, b) = tokio::join!(
            f.svc.retire("kerja", "w9:p1", RetireWhy::Auto),
            f.svc.retire("kerja", "w9:p1", RetireWhy::Auto)
        );
        a.unwrap();
        b.unwrap();
        assert_eq!(close_count(&f), 1);
        assert_eq!(prompts(&f).len(), 1, "{:?}", prompts(&f));
        assert_eq!(alerts(&f).len(), 1);
        // The senior accepted first, then a stale auto retire arrives: nothing more.
        let f = reported().await;
        f.svc.retire("kerja", "w9:p1", RetireWhy::Accepted).await.unwrap();
        f.svc.retire("kerja", "w9:p1", RetireWhy::Auto).await.unwrap();
        assert_eq!(close_count(&f), 1);
        assert!(prompts(&f).is_empty());
        assert!(alerts(&f).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn retire_keeps_the_agent_tracked_when_close_fails() {
        let f = reported().await;
        f.api.set("workspace.close", Err("boom".into()));
        let (out, _r, _c) = ReplySink::test_pair(2);
        let retire = TeamOp::RetireAssistant { pane: "w9:p1".into() };
        let e = f.svc.handle(holder("w1:p2"), retire, &out).await.unwrap_err();
        assert!(e.contains("boom"), "{e}");
        assert_eq!(assistant(&f).state, MemberState::Review);
        assert_eq!(f.gate.holder_leases(&holder("w9:p1")).len(), 2);
        // The next tick retries an auto retire; it still fails quietly, then succeeds.
        set_now(&f, 1000 + AUTO_RETIRE_MS);
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Review);
        assert!(alerts(&f).is_empty());
        f.api.set("workspace.close", Ok(json!({})));
        f.svc.tick().await;
        assert_eq!(assistant(&f).state, MemberState::Retired);
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn close_team_keeps_team_when_a_space_will_not_close() {
        let f = team_with_assistant().await;
        f.api.set("workspace.close", Err("boom".into()));
        let e = f.svc.close_team("kerja", "epic-toko").await.unwrap_err();
        assert!(e.contains("boom"), "{e}");
        let t = &f.svc.view().teams[0];
        assert!(!t.closed);
        assert!(t.members.iter().all(|m| m.state != MemberState::Retired), "{:?}", t.members);
        assert_eq!(f.gate.holder_leases(&holder("w9:p1")).len(), 2);
        f.api.set("workspace.close", Ok(json!({})));
        f.svc.close_team("kerja", "epic-toko").await.unwrap();
        assert!(f.svc.view().teams.is_empty());
        assert!(f.gate.holder_leases(&holder("w9:p1")).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn failed_member_cannot_call_team_tools() {
        let f = team_with_assistant().await;
        f.svc.mutate(|file| file.teams[0].members.iter_mut().find(|m| m.pane == "w9:p1").unwrap().state = MemberState::Failed).unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let file = write_report(&f, "laporan.md");
        let e = f.svc.handle(holder("w9:p1"), report("selesai", "x", &file), &out).await.unwrap_err();
        assert_eq!(e, "pane ini bukan anggota tim Studio");
        assert_eq!(assistant(&f).state, MemberState::Failed);
        let say = TeamOp::SendMessage { to: "w1:p2".into(), text: "halo".into(), task: None };
        assert_eq!(f.svc.handle(holder("w9:p1"), say, &out).await.unwrap_err(), "pane ini bukan anggota tim Studio");
    }
}
