use super::proto::{Reply, Request};
use super::server::{BoxFuture, ControlHandler, ReplySink};
use crate::gate::{GateName, GateService};
use crate::memory::MemoryWatch;
use crate::queue::scheduler::QueueService;
use crate::reminders::{self, scheduler::ReminderService};
use crate::gate::lease::LeaseHolder;
use crate::studio::state::StudioSettings;
use crate::studio::team_config::CallerInfo;
use crate::team::service::TeamService;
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
    /// Team settings; `None` in CLI-side tests.
    pub studio: Option<Arc<StudioSettings>>,
    /// Resolves who a pane is; `None` until persona teams exist.
    pub caller_lookup: Option<CallerLookup>,
    /// Persona teams; `None` in CLI-side tests.
    pub teams: Option<Arc<TeamService>>,
    /// Marks a favorite done in the GUI; `None` when the app does not run it (CLI tests).
    pub favorites: Option<FavoriteBridge>,
}

/// Takes a path, finds the favorite that owns it and tells the GUI to mark it done.
/// Returns that favorite, or the message for the caller.
pub type FavoriteBridge = Arc<dyn Fn(&str) -> Result<Vec<crate::app::persist::FavSpace>, String> + Send + Sync>;

pub type CallerLookup = Arc<dyn Fn(&LeaseHolder) -> Option<CallerInfo> + Send + Sync>;

fn team_config_reply(studio: Option<&StudioSettings>, lookup: Option<&CallerLookup>, cwd: &str, holder: Option<&LeaseHolder>) -> Reply {
    let Some(st) = studio else { return Reply::Error { message: "Adinverse Studio belum berjalan".into() } };
    let settings = st.get();
    let limits = crate::memory::Limits::load(st.dir());
    let layer = crate::studio::layer::load_layer(std::path::Path::new(cwd), &settings);
    let caller = holder.zip(lookup).and_then(|(h, f)| f(h));
    Reply::Json(crate::studio::team_config::team_config(&settings, &limits, layer.as_ref(), caller.as_ref()))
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
        Request::HeavyAcquire { .. }
        | Request::WaitCapacity { .. }
        | Request::SlotLease { .. }
        | Request::AccountLease { .. }
        | Request::LeaseRelease { .. }
        | Request::LeaseRenew { .. }
        | Request::LeaseReleaseHolder { .. }
        | Request::LeaseList
        | Request::TeamConfig { .. }
        | Request::Team { .. }
        | Request::ConsumeGrant { .. }
        | Request::FavoriteDone { .. } => {
            Reply::Error { message: "belum tersedia".into() }
        }
    }
}

fn is_lease_request(req: &Request) -> bool {
    matches!(
        req,
        Request::SlotLease { .. }
            | Request::AccountLease { .. }
            | Request::LeaseRelease { .. }
            | Request::LeaseRenew { .. }
            | Request::LeaseReleaseHolder { .. }
            | Request::LeaseList
    )
}

/// Lease requests. Every `holder` is client-supplied: the socket is same-user and local, not
/// a security boundary. The `assistant:*` gates stay with the in-app API.
async fn serve_lease(g: &Arc<GateService>, req: Request, out: ReplySink) {
    use crate::gate::lease::{IdKind, LeaseKind};
    let reply = match req {
        Request::SlotLease { gate, .. } if gate.is_assistant() => {
            Reply::Error { message: "gerbang asisten diatur Adinverse Studio, tidak bisa lewat kontrol".into() }
        }
        Request::SlotLease { gate, expect_mb, timeout_s, holder } => {
            match g.lease_slot(gate, expect_mb, holder, timeout_s, &out).await {
                Ok(info) => Reply::Lease(info),
                Err(reason) => Reply::Denied { reason },
            }
        }
        Request::AccountLease { pools, timeout_s, holder } => match g.lease_accounts(pools, holder, timeout_s, &out).await {
            Ok(info) => Reply::Lease(info),
            Err(reason) => Reply::Denied { reason },
        },
        Request::LeaseRelease { id, holder } => match LeaseKind::of_id(&id) {
            Some(kind @ (IdKind::Slot | IdKind::Accounts)) => match g.release_lease_of(kind, &id, &holder) {
                Ok(()) => Reply::Ok,
                Err(message) => Reply::Error { message },
            },
            None => Reply::Error { message: format!("id lease tidak dikenal: {id}") },
        },
        Request::LeaseRenew { id, holder } => match g.renew_lease(&id, &holder) {
            Ok(info) => Reply::Lease(info),
            Err(message) => Reply::Error { message },
        },
        // `include_assistant` from a client is ignored: `assistant:*` slots stay with the app.
        Request::LeaseReleaseHolder { holder, .. } => Reply::Released { count: g.release_holder(&holder, false) },
        Request::LeaseList => Reply::Leases { leases: g.list_leases(), usage: g.usage() },
        _ => Reply::Error { message: "bukan permintaan lease".into() },
    };
    out.send(reply).await;
}

impl ControlHandler for AppControl {
    fn handle(&self, req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
        let svc = self.reminders.clone();
        let memory = self.memory.clone();
        let gate = self.gate.clone();
        let queue = self.queue.clone();
        let studio = self.studio.clone();
        let lookup = self.caller_lookup.clone();
        let teams = self.teams.clone();
        let favorites = self.favorites.clone();
        Box::pin(async move {
            // Waiting requests run on the async side: they hold the lease until hang-up.
            match (req, gate) {
                (Request::HeavyAcquire { gate: Some(name), .. }, Some(_)) if name.is_assistant() => {
                    out.send(Reply::Error { message: "gerbang asisten diatur Adinverse Studio, tidak bisa lewat kontrol".into() }).await;
                }
                (req, Some(g)) if is_lease_request(&req) => serve_lease(&g, req, out).await,
                (req, None) if is_lease_request(&req) => {
                    out.send(Reply::Error { message: "gerbang memori belum berjalan".into() }).await;
                }
                (Request::HeavyAcquire { expect_mb, label, gate: name, holder }, Some(g)) => {
                    if let Some(h) = &holder {
                        g.touch(h);
                    }
                    g.serve_slot(name.unwrap_or_else(GateName::heavy), expect_mb, label, holder, out).await
                }
                (Request::WaitCapacity { expect_mb, timeout_s }, Some(g)) => {
                    g.serve_capacity(expect_mb, timeout_s, out).await
                }
                (Request::HeavyAcquire { .. } | Request::WaitCapacity { .. }, None) => {
                    out.send(Reply::Error { message: "gerbang memori belum berjalan".into() }).await;
                }
                (Request::FavoriteDone { path }, _) => {
                    let reply = match favorites {
                        None => Reply::Error { message: "Adinverse Studio belum berjalan".into() },
                        // Reads state.json: off the async runtime.
                        Some(f) => tokio::task::spawn_blocking(move || match f(&path) {
                            Ok(favs) => Reply::Json(serde_json::json!({
                                "marked": favs
                                    .iter()
                                    .map(|f| serde_json::json!({
                                        "session": f.session,
                                        "workspaceId": f.workspace_id,
                                        "label": f.label,
                                    }))
                                    .collect::<Vec<_>>(),
                            })),
                            Err(message) => Reply::Error { message },
                        })
                        .await
                        .unwrap_or_else(|e| Reply::Error { message: e.to_string() }),
                    };
                    out.send(reply).await;
                }
                (Request::TeamConfig { cwd, holder }, _) => {
                    let reply = tokio::task::spawn_blocking(move || team_config_reply(studio.as_deref(), lookup.as_ref(), &cwd, holder.as_ref()))
                        .await
                        .unwrap_or_else(|e| Reply::Error { message: e.to_string() });
                    out.send(reply).await;
                }
                (Request::Team { holder, op }, _) => {
                    let reply = match teams {
                        None => Reply::Error { message: "tim belum berjalan".into() },
                        Some(t) => match t.handle(holder, op, &out).await {
                            Ok(v) => Reply::Json(v),
                            Err(message) => Reply::Error { message },
                        },
                    };
                    out.send(reply).await;
                }
                (Request::ConsumeGrant { holder, target, args }, _) => {
                    let reply = match teams {
                        None => Reply::Error { message: "tim belum berjalan".into() },
                        // Reads STUDIO.md and the team Makefile: off the async runtime.
                        Some(t) => tokio::task::spawn_blocking(move || Reply::Json(t.consume_grant(&holder, &target, &args)))
                            .await
                            .unwrap_or_else(|e| Reply::Error { message: e.to_string() }),
                    };
                    out.send(reply).await;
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
            Arc::new(AppControl { reminders: ReminderService::headless(dir.path()), memory: None, gate: Some(gate.clone()), queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }),
        );
        let mut conn = connect(&name).await.unwrap();
        let req = Request::HeavyAcquire { expect_mb: None, label: "x".into(), gate: Some(GateName::parse("assistant:fe").unwrap()), holder: None };
        assert!(matches!(request(&mut conn, &req).await.unwrap(), Reply::Error { .. }));
        assert_eq!(gate.state().in_use_of(&GateName::parse("assistant:fe").unwrap()), 0);
    }

    async fn lease_server() -> (tempfile::TempDir, Arc<crate::gate::GateService>, crate::control::ControlConn, impl Sized) {
        use crate::control::{connect, control_name, spawn_server};
        let dir = tempfile::tempdir().unwrap();
        let name = control_name(dir.path(), &dir.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let (tx, rx) = watch::channel(Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() });
        std::mem::forget(tx);
        let gate = crate::gate::GateService::with_limits(
            rx,
            Arc::new(crate::reminders::scheduler::NullEmitter),
            dir.path().to_path_buf(),
            crate::memory::Limits::default(),
        );
        let srv = spawn_server(
            name.clone(),
            Arc::new(AppControl { reminders: ReminderService::headless(dir.path()), memory: None, gate: Some(gate.clone()), queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }),
        );
        let conn = connect(&name).await.unwrap();
        (dir, gate, conn, srv)
    }

    fn holder(pane: &str) -> crate::gate::lease::LeaseHolder {
        crate::gate::lease::LeaseHolder { session: "s".into(), pane: pane.into() }
    }

    #[tokio::test]
    async fn lease_requests_roundtrip() {
        use crate::control::request;
        let (_dir, _gate, mut conn, _srv) = lease_server().await;
        let slot = Request::SlotLease { gate: GateName::browser(), expect_mb: None, timeout_s: 5, holder: holder("p") };
        let Reply::Lease(info) = request(&mut conn, &slot).await.unwrap() else { panic!("bukan Lease") };
        assert_eq!(info.id, "s1");
        assert!(matches!(info.kind, crate::gate::lease::LeaseKind::Slot { slot: 1, .. }));
        match request(&mut conn, &Request::LeaseList).await.unwrap() {
            Reply::Leases { leases, usage } => {
                assert_eq!(leases, vec![info.clone()]);
                let u = usage.iter().find(|u| u.gate == GateName::browser()).unwrap();
                assert_eq!((u.in_use, u.slots), (1, 4));
            }
            other => panic!("{other:?}"),
        }
        let other_pane = Request::LeaseRelease { id: "s1".into(), holder: holder("q") };
        assert_eq!(
            request(&mut conn, &other_pane).await.unwrap(),
            Reply::Error { message: "lease s1 milik pane lain".into() }
        );
        let renew = Request::LeaseRenew { id: "s1".into(), holder: holder("p") };
        assert!(matches!(request(&mut conn, &renew).await.unwrap(), Reply::Lease(_)));
        let all = Request::LeaseReleaseHolder { holder: holder("p"), include_assistant: false };
        assert_eq!(request(&mut conn, &all).await.unwrap(), Reply::Released { count: 1 });
        let again = Request::LeaseRelease { id: "s1".into(), holder: holder("p") };
        assert!(matches!(request(&mut conn, &again).await.unwrap(), Reply::Error { .. }));
    }

    #[tokio::test]
    async fn slot_lease_rejects_assistant_gate() {
        use crate::control::request;
        let (_dir, gate, mut conn, _srv) = lease_server().await;
        let a = GateName::parse("assistant:fe").unwrap();
        let req = Request::SlotLease { gate: a.clone(), expect_mb: None, timeout_s: 1, holder: holder("p") };
        assert!(matches!(request(&mut conn, &req).await.unwrap(), Reply::Error { .. }));
        assert_eq!(gate.state().in_use_of(&a), 0);
        assert!(gate.list_leases().is_empty());
    }

    #[tokio::test]
    async fn client_frames_cannot_end_or_renew_assistant_leases() {
        use crate::control::{ReplySink, request};
        let (_dir, gate, mut conn, _srv) = lease_server().await;
        let fe = GateName::parse("assistant:fe").unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let a = gate.lease_slot(fe.clone(), None, holder("p"), 5, &out).await.unwrap();
        let all = Request::LeaseReleaseHolder { holder: holder("p"), include_assistant: true };
        assert_eq!(request(&mut conn, &all).await.unwrap(), Reply::Released { count: 0 });
        let rel = Request::LeaseRelease { id: a.id.clone(), holder: holder("p") };
        assert!(matches!(request(&mut conn, &rel).await.unwrap(), Reply::Error { .. }));
        let renew = Request::LeaseRenew { id: a.id.clone(), holder: holder("p") };
        assert!(matches!(request(&mut conn, &renew).await.unwrap(), Reply::Error { .. }));
        assert_eq!(gate.list_leases(), vec![a]);
        assert_eq!(gate.state().in_use_of(&fe), 1);
    }

    #[tokio::test]
    async fn heavy_acquire_with_holder_touches_leases() {
        use crate::control::request;
        let (_dir, gate, mut conn, _srv) = lease_server().await;
        let slot = Request::SlotLease { gate: GateName::browser(), expect_mb: None, timeout_s: 5, holder: holder("p") };
        let Reply::Lease(before) = request(&mut conn, &slot).await.unwrap() else { panic!() };
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let acq = Request::HeavyAcquire { expect_mb: None, label: "x".into(), gate: None, holder: Some(holder("p")) };
        assert!(matches!(request(&mut conn, &acq).await.unwrap(), Reply::Granted { .. }));
        let after = gate.list_leases().into_iter().find(|l| l.id == before.id).unwrap();
        assert!(after.expires_ms > before.expires_ms);
    }

    #[tokio::test]
    async fn lease_requests_without_gate_error() {
        use crate::control::{connect, control_name, request, spawn_server};
        let dir = tempfile::tempdir().unwrap();
        let name = control_name(dir.path(), &dir.path().file_name().unwrap().to_string_lossy().replace('.', ""));
        let _srv = spawn_server(
            name.clone(),
            Arc::new(AppControl { reminders: ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }),
        );
        let mut conn = connect(&name).await.unwrap();
        let reply = request(&mut conn, &Request::LeaseList).await.unwrap();
        assert_eq!(reply, Reply::Error { message: "gerbang memori belum berjalan".into() });
    }
}
