use crate::reminders::store::{Origin, Reminder};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

/// Memory snapshot reported by the GUI.
pub use crate::memory::sampler::MemoryStatus;

pub use crate::queue::{QueuedTask, TaskSpec};
use crate::gate::lease::{LeaseHolder, LeaseInfo};
use crate::gate::GateUsage;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    Ping,
    /// Marks the favorite owning `path` (the folder or its nearest parent) done.
    /// `Json {session, workspaceId, label}` or `Error`.
    FavoriteDone { path: String },
    Remind {
        at: DateTime<Local>,
        message: String,
        title: Option<String>,
        origin: Origin,
    },
    ListReminders,
    CancelReminder {
        id: String,
    },
    Notify {
        title: String,
        body: Option<String>,
    },
    MemoryStatus,
    /// Replies with zero or more `Waiting`, then one `Granted` or `Denied`. The slot stays
    /// leased while the connection is open; closing it releases the slot.
    HeavyAcquire {
        expect_mb: Option<u64>,
        label: String,
        /// `None` = `heavy`, so frames from older clients keep working. Client-supplied: the
        /// control socket is same-user and local, not a security boundary. The handler
        /// still refuses `assistant:*`, which only the in-app GateService API may take.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gate: Option<crate::gate::GateName>,
        /// The pane the command runs in; the lease book counts it as active (`touch`) so its
        /// leases do not expire while it keeps working. Client-supplied like every
        /// `holder` in these frames: same-user local socket, not a security boundary.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holder: Option<LeaseHolder>,
    },
    /// Keeps a slot of `gate` for `holder` until released or expired. Zero or more `Waiting`,
    /// then `Lease` or `Denied`. `assistant:*` gates are refused.
    SlotLease { gate: crate::gate::GateName, expect_mb: Option<u64>, timeout_s: u64, holder: LeaseHolder },
    /// One account of every pool for `holder`, all or nothing. Zero or more `Waiting`, then
    /// `Lease` or `Denied`.
    AccountLease { pools: Vec<String>, timeout_s: u64, holder: LeaseHolder },
    /// `Ok` or `Error`.
    LeaseRelease { id: String, holder: LeaseHolder },
    /// `Lease` or `Error`.
    LeaseRenew { id: String, holder: LeaseHolder },
    /// Ends every lease of `holder`; replies `Released`.
    LeaseReleaseHolder { holder: LeaseHolder, include_assistant: bool },
    LeaseList,
    /// Replies with zero or more `Waiting`, then one `Granted` or `Denied`.
    WaitCapacity {
        expect_mb: u64,
        timeout_s: u64,
    },
    QueueAdd(TaskSpec),
    QueueList,
    QueueCancel {
        id: String,
    },
    /// Konfigurasi tim untuk `cwd`; `Json` atau `Error`.
    TeamConfig {
        cwd: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holder: Option<LeaseHolder>,
    },
    /// Operasi tim dari pane `holder`: nol atau lebih `Waiting`, lalu `Json` atau `Error`.
    Team { holder: LeaseHolder, op: crate::team::ops::TeamOp },
    /// Hook of a team pane: may `holder` run team Makefile target `target` with `args` now? The
    /// hook has already identified the Makefile. Uses up the one-time grant when it may. `Json({ok, reason?})`.
    ConsumeGrant { holder: LeaseHolder, target: String, args: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "reply",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reply {
    Ok,
    Pong { version: String },
    Reminder(Reminder),
    Reminders(Vec<Reminder>),
    Memory(MemoryStatus),
    Waiting { reason: String, awaiting_user: bool },
    Granted { slot: u8 },
    Denied { reason: String },
    /// A task was added at `position` among the queued tasks (1-based).
    Queued { task: QueuedTask, position: usize },
    Tasks(Vec<QueuedTask>),
    Error { message: String },
    Lease(LeaseInfo),
    Leases { leases: Vec<LeaseInfo>, usage: Vec<GateUsage> },
    Released { count: usize },
    Json(serde_json::Value),
}

/// One line on the wire: `{"id":1,"req":{"cmd":"ping"}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestFrame {
    pub id: u64,
    pub req: Request,
}

/// One line on the wire: `{"id":1,"reply":{"reply":"pong","data":{"version":"0.1.0"}}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplyFrame {
    pub id: u64,
    pub reply: Reply,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::store::ReminderState;

    fn reminder() -> Reminder {
        let at: DateTime<Local> = "2026-11-27T09:00:00+07:00".parse::<DateTime<chrono::FixedOffset>>()
            .unwrap()
            .with_timezone(&Local);
        Reminder {
            id: "r1".into(),
            at,
            message: "m".into(),
            title: None,
            origin: Origin::default(),
            created: at,
            state: ReminderState::Active,
            fired: false,
        }
    }

    fn holder() -> crate::gate::lease::LeaseHolder {
        crate::gate::lease::LeaseHolder { session: "s".into(), pane: "p".into() }
    }

    fn lease() -> crate::gate::lease::LeaseInfo {
        crate::gate::lease::LeaseInfo {
            id: "s1".into(),
            holder: holder(),
            kind: crate::gate::lease::LeaseKind::Slot { gate: crate::gate::GateName::browser(), slot: 1 },
            acquired_ms: 1,
            expires_ms: 2,
        }
    }

    fn task() -> QueuedTask {
        let at = reminder().at;
        QueuedTask {
            id: "t1".into(),
            spec: TaskSpec { title: "a".into(), prompt: "b".into(), session: "s".into(), cwd: "/".into(), ..Default::default() },
            state: crate::queue::TaskState::Failed { message: "m".into() },
            created: at,
            launched: Some(at),
            finished: None,
            workspace_id: Some("w1".into()),
            pane_id: None,
            seen_working: true,
            agent_ready: true,
            message: Some("m".into()),
        }
    }

    #[test]
    fn wire_format_is_tagged_camel_case() {
        let s = serde_json::to_string(&RequestFrame { id: 3, req: Request::Ping }).unwrap();
        assert_eq!(s, r#"{"id":3,"req":{"cmd":"ping"}}"#);
        let s = serde_json::to_string(&Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: None, holder: None }).unwrap();
        assert_eq!(s, r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x"}"#);
        let old: Request = serde_json::from_str(r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x"}"#).unwrap();
        assert_eq!(old, Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: None, holder: None });
        let g = Some(crate::gate::GateName::browser());
        let s = serde_json::to_string(&Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: g, holder: None }).unwrap();
        assert_eq!(s, r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x","gate":"browser"}"#);
        let s = serde_json::to_string(&Request::SlotLease { gate: crate::gate::GateName::browser(), expect_mb: None, timeout_s: 120, holder: holder() }).unwrap();
        assert_eq!(s, r#"{"cmd":"slotLease","gate":"browser","expectMb":null,"timeoutS":120,"holder":{"session":"s","pane":"p"}}"#);
        let s = serde_json::to_string(&Reply::Waiting { reason: "r".into(), awaiting_user: true }).unwrap();
        assert_eq!(s, r#"{"reply":"waiting","data":{"reason":"r","awaitingUser":true}}"#);
    }

    #[test]
    fn team_request_wire_format() {
        let r = Request::Team { holder: holder(), op: crate::team::ops::TeamOp::SpawnSenior { persona: "senior-be".into() } };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"cmd":"team","holder":{"session":"s","pane":"p"},"op":{"op":"spawnSenior","persona":"senior-be"}}"#
        );
    }

    #[test]
    fn every_variant_roundtrips() {
        let reqs = vec![
            Request::Ping,
            Request::Remind { at: reminder().at, message: "m".into(), title: Some("t".into()), origin: Origin::default() },
            Request::ListReminders,
            Request::CancelReminder { id: "r1".into() },
            Request::Notify { title: "t".into(), body: None },
            Request::MemoryStatus,
            Request::HeavyAcquire { expect_mb: None, label: "l".into(), gate: None, holder: None },
            Request::HeavyAcquire { expect_mb: None, label: "l".into(), gate: Some(crate::gate::GateName::browser()), holder: Some(holder()) },
            Request::SlotLease { gate: crate::gate::GateName::browser(), expect_mb: Some(5), timeout_s: 9, holder: holder() },
            Request::AccountLease { pools: vec!["p".into()], timeout_s: 3, holder: holder() },
            Request::LeaseRelease { id: "s1".into(), holder: holder() },
            Request::LeaseRenew { id: "a2".into(), holder: holder() },
            Request::LeaseReleaseHolder { holder: holder(), include_assistant: true },
            Request::LeaseList,
            Request::WaitCapacity { expect_mb: 1, timeout_s: 2 },
            Request::QueueAdd(task().spec),
            Request::QueueList,
            Request::QueueCancel { id: "q".into() },
            Request::TeamConfig { cwd: "/x".into(), holder: None },
            Request::TeamConfig { cwd: "/x".into(), holder: Some(holder()) },
            Request::Team { holder: holder(), op: crate::team::ops::TeamOp::SpawnSenior { persona: "senior-be".into() } },
            Request::Team {
                holder: holder(),
                op: crate::team::ops::TeamOp::RequestApproval { target: "push".into(), summary: "kirim".into(), args: vec!["BRANCH=fe-1".into()] },
            },
            Request::Team {
                holder: holder(),
                op: crate::team::ops::TeamOp::ReportAction { approval: "ap1".into(), ok: false, note: Some("gagal".into()) },
            },
            Request::ConsumeGrant { holder: holder(), target: "push".into(), args: vec!["BRANCH=fe-1".into()] },
        ];
        for req in reqs {
            let f = RequestFrame { id: 1, req };
            let s = serde_json::to_string(&f).unwrap();
            assert_eq!(serde_json::from_str::<RequestFrame>(&s).unwrap(), f, "{s}");
        }
        let replies = vec![
            Reply::Ok,
            Reply::Pong { version: "v".into() },
            Reply::Reminder(reminder()),
            Reply::Reminders(vec![reminder()]),
            Reply::Memory(MemoryStatus::default()),
            Reply::Waiting { reason: "r".into(), awaiting_user: false },
            Reply::Granted { slot: 1 },
            Reply::Denied { reason: "d".into() },
            Reply::Queued { task: task(), position: 2 },
            Reply::Tasks(vec![task()]),
            Reply::Error { message: "e".into() },
            Reply::Lease(lease()),
            Reply::Leases { leases: vec![lease()], usage: vec![crate::gate::GateUsage { gate: crate::gate::GateName::browser(), in_use: 1, slots: 4 }] },
            Reply::Released { count: 2 },
            Reply::Json(serde_json::json!({"enabled": true})),
        ];
        for reply in replies {
            let f = ReplyFrame { id: 2, reply };
            let s = serde_json::to_string(&f).unwrap();
            assert_eq!(serde_json::from_str::<ReplyFrame>(&s).unwrap(), f, "{s}");
        }
    }
}
