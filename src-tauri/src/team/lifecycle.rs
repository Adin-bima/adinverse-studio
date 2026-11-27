//! The end of an assistant's life: it reports (`report_task`), its senior accepts it
//! (`retire_assistant`), or a timer, a dead pane or a closed team retires it.

use super::messages::Queued;
use super::model::*;
use super::service::TeamService;
use crate::gate::lease::LeaseHolder;
use crate::studio::personas::Role;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

const MAX_SUMMARY_LINES: usize = 15;
const MAX_SUMMARY_CHARS: usize = 1500;

/// Why an assistant is retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // `Auto` and `Closed` are used by the report timer and team close.
pub(crate) enum RetireWhy {
    Accepted,
    Auto,
    Closed,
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
        self.retire(&holder.session, pane, RetireWhy::Accepted).await;
        Ok(json!({ "retired": true }))
    }

    /// Frees everything the assistant holds (its `assistant:*` slots too), closes its space
    /// and marks it `Retired`. Its worktree and branch stay.
    pub(crate) async fn retire(self: &Arc<Self>, session: &str, pane: &str, _why: RetireWhy) {
        let Some(ws) = self.lock().member(session, pane).filter(|(_, m)| m.role == Role::Assistant).map(|(_, m)| m.workspace_id.clone()) else {
            return;
        };
        self.gate.release_holder(&LeaseHolder { session: session.to_string(), pane: pane.to_string() }, true);
        let _ = self.api.call(session, "workspace.close", json!({ "workspace_id": ws })).await;
        let saved = self.mutate(|f| {
            if let Some((t, i)) = f.member_mut(session, pane) {
                t.members[i].state = MemberState::Retired;
            }
        });
        if let Err(e) = saved {
            eprintln!("pensiun {pane}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ReplySink;
    use crate::gate::GateName;
    use crate::memory::limits::Limits;
    use crate::model::AgentStatus;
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
        f.svc.retire("kerja", "w9:p1", RetireWhy::Auto).await;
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
}
