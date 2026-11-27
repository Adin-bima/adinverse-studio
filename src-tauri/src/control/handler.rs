use super::proto::{Reply, Request};
use super::server::{BoxFuture, ControlHandler, ReplySink};
use crate::gate::{GateName, GateService};
use crate::memory::MemoryWatch;
use crate::queue::scheduler::QueueService;
use crate::reminders::{self, scheduler::ReminderService};
use std::sync::Arc;

/// GUI-side handler. Reminders go through the `ReminderService`, so its scheduler wakes
/// and the sidebar updates; the CLI's file fallback only applies when the GUI is not running.
pub struct AppControl {
    pub reminders: Arc<ReminderService>,
    /// `None` without a running sampler (CLI-side tests).
    pub memory: Option<MemoryWatch>,
    /// Heavy-slot leases and capacity waits; `None` in CLI-side tests.
    pub gate: Option<Arc<GateService>>,
    /// Agent task queue; `None` in CLI-side tests (the CLI then writes `queue.json`).
    pub queue: Option<Arc<QueueService>>,
}

fn io_reply<T>(r: std::io::Result<T>, ok: impl FnOnce(T) -> Reply) -> Reply {
    match r {
        Ok(v) => ok(v),
        Err(e) => Reply::Error { message: e.to_string() },
    }
}

fn handle_queue(q: Option<&QueueService>, req: Request) -> Reply {
    let Some(q) = q else { return Reply::Error { message: crate::queue::NOT_RUNNING_MESSAGE.into() } };
    let r = match req {
        Request::QueueAdd(spec) => q.add(spec).map(|(task, position)| Reply::Queued { task, position }),
        Request::QueueList => q.list().map(|f| Reply::Tasks(f.tasks)),
        Request::QueueCancel { id } => q.cancel(&id).map(|()| Reply::Ok),
        _ => Err("bukan permintaan antrian".into()),
    };
    r.unwrap_or_else(|message| Reply::Error { message })
}

fn handle_sync(svc: &ReminderService, memory: Option<&MemoryWatch>, queue: Option<&QueueService>, req: Request) -> Reply {
    match req {
        Request::QueueAdd(_) | Request::QueueList | Request::QueueCancel { .. } => handle_queue(queue, req),
        Request::Ping => Reply::Pong { version: env!("CARGO_PKG_VERSION").into() },
        Request::Remind { at, message, title, origin } => {
            io_reply(svc.add(at, message, title, origin), Reply::Reminder)
        }
        Request::ListReminders => io_reply(svc.list(), Reply::Reminders),
        Request::CancelReminder { id } => io_reply(svc.cancel(&id), |found| {
            if found {
                Reply::Ok
            } else {
                Reply::Error { message: reminders::not_found_message(&id) }
            }
        }),
        Request::Notify { title, body } => {
            svc.notify_message(&title, body.as_deref().unwrap_or(""));
            Reply::Ok
        }
        Request::MemoryStatus => match memory {
            Some(m) => {
                let st = m.status();
                if st.is_ready() {
                    Reply::Memory(st)
                } else {
                    Reply::Error { message: "belum siap".into() }
                }
            }
            None => Reply::Error { message: "pemantau memori belum berjalan".into() },
        },
        Request::HeavyAcquire { .. } | Request::WaitCapacity { .. } => {
            Reply::Error { message: "belum tersedia".into() }
        }
    }
}

impl ControlHandler for AppControl {
    fn handle(&self, req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
        let svc = self.reminders.clone();
        let memory = self.memory.clone();
        let gate = self.gate.clone();
        let queue = self.queue.clone();
        Box::pin(async move {
            // Waiting requests run on the async side: they hold the lease until hang-up.
            match (req, gate) {
                (Request::HeavyAcquire { gate: Some(name), .. }, Some(_)) if name.is_assistant() => {
                    out.send(Reply::Error { message: "gerbang asisten diatur Adinverse Studio, tidak bisa lewat kontrol".into() }).await;
                }
                (Request::HeavyAcquire { expect_mb, label, gate: name }, Some(g)) => {
                    g.serve_slot(name.unwrap_or_else(GateName::heavy), expect_mb, label, out).await
                }
                (Request::WaitCapacity { expect_mb, timeout_s }, Some(g)) => {
                    g.serve_capacity(expect_mb, timeout_s, out).await
                }
                (Request::HeavyAcquire { .. } | Request::WaitCapacity { .. }, None) => {
                    out.send(Reply::Error { message: "gerbang memori belum berjalan".into() }).await;
                }
                (req, _) => {
                    let reply = tokio::task::spawn_blocking(move || handle_sync(&svc, memory.as_ref(), queue.as_deref(), req))
                        .await
                        .unwrap_or_else(|e| Reply::Error { message: e.to_string() });
                    out.send(reply).await;
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{History, Sample};
    use tokio::sync::watch;

    #[test]
    fn memory_status_reports_latest_sample_and_history() {
        let svc = ReminderService::headless(tempfile::tempdir().unwrap().path());
        assert!(matches!(handle_sync(&svc, None, None, Request::MemoryStatus), Reply::Error { .. }));
        let (tx, rx) = watch::channel(Sample::default());
        let history = Arc::new(History::default());
        history.push(1, 5000);
        assert!(matches!(handle_sync(&svc, Some(&MemoryWatch { rx: rx.clone(), history: history.clone() }), None, Request::MemoryStatus), Reply::Error { message } if message == "belum siap"));
        tx.send(Sample { at_ms: 1, avail_mb: 5000, ..Default::default() }).unwrap();
        let w = MemoryWatch { rx, history };
        match handle_sync(&svc, Some(&w), None, Request::MemoryStatus) {
            Reply::Memory(m) => {
                assert_eq!(m.sample.avail_mb, 5000);
                assert_eq!(m.history, vec![(1, 5000)]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn assistant_gate_frames_from_clients_are_rejected() {
        use crate::control::{connect, control_name, request, spawn_server};
        let dir = tempfile::tempdir().unwrap();
        let name = control_name(dir.path(), &dir.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let (_tx, rx) = watch::channel(Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() });
        let gate = crate::gate::GateService::with_limits(
            rx,
            Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.path().to_path_buf(),
            crate::memory::Limits::default(),
        );
        let _srv = spawn_server(
            name.clone(),
            Arc::new(AppControl { reminders: ReminderService::headless(dir.path()), memory: None, gate: Some(gate.clone()), queue: None }),
        );
        let mut conn = connect(&name).await.unwrap();
        let req = Request::HeavyAcquire { expect_mb: None, label: "x".into(), gate: Some(GateName::parse("assistant:fe").unwrap()) };
        assert!(matches!(request(&mut conn, &req).await.unwrap(), Reply::Error { .. }));
        assert_eq!(gate.state().in_use_of(&GateName::parse("assistant:fe").unwrap()), 0);
    }
}
