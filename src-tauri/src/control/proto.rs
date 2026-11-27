use crate::reminders::store::{Origin, Reminder};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

/// Memory snapshot reported by the GUI.
pub use crate::memory::sampler::MemoryStatus;

pub use crate::queue::{QueuedTask, TaskSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    Ping,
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
    },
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
        let s = serde_json::to_string(&Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: None }).unwrap();
        assert_eq!(s, r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x"}"#);
        let old: Request = serde_json::from_str(r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x"}"#).unwrap();
        assert_eq!(old, Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: None });
        let g = Some(crate::gate::GateName::browser());
        let s = serde_json::to_string(&Request::HeavyAcquire { expect_mb: Some(10), label: "x".into(), gate: g }).unwrap();
        assert_eq!(s, r#"{"cmd":"heavyAcquire","expectMb":10,"label":"x","gate":"browser"}"#);
        let s = serde_json::to_string(&Reply::Waiting { reason: "r".into(), awaiting_user: true }).unwrap();
        assert_eq!(s, r#"{"reply":"waiting","data":{"reason":"r","awaitingUser":true}}"#);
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
            Request::HeavyAcquire { expect_mb: None, label: "l".into(), gate: None },
            Request::HeavyAcquire { expect_mb: None, label: "l".into(), gate: Some(crate::gate::GateName::browser()) },
            Request::WaitCapacity { expect_mb: 1, timeout_s: 2 },
            Request::QueueAdd(task().spec),
            Request::QueueList,
            Request::QueueCancel { id: "q".into() },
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
        ];
        for reply in replies {
            let f = ReplyFrame { id: 2, reply };
            let s = serde_json::to_string(&f).unwrap();
            assert_eq!(serde_json::from_str::<ReplyFrame>(&s).unwrap(), f, "{s}");
        }
    }
}
