use super::*;
use interprocess::local_socket::{tokio::Stream, traits::tokio::Stream as _};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

struct Fake {
    disconnected: Arc<Notify>,
    seen: Mutex<Vec<Request>>,
    leases: AtomicUsize,
    flooded: AtomicUsize,
}

impl ControlHandler for Fake {
    fn handle(&self, req: Request, out: ReplySink) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(req.clone());
            match req {
                Request::Ping => {
                    out.send(Reply::Pong { version: "t".into() }).await;
                }
                Request::HeavyAcquire { .. } => {
                    self.leases.fetch_add(1, Ordering::SeqCst);
                    out.send(Reply::Waiting { reason: "r".into(), awaiting_user: false }).await;
                    out.send(Reply::Granted { slot: 1 }).await;
                    out.closed().await;
                    self.disconnected.notify_one();
                }
                Request::QueueList => {
                    for _ in 0..1000 {
                        if !out.send(Reply::Error { message: "x".repeat(8 * 1024) }).await {
                            return;
                        }
                        self.flooded.fetch_add(1, Ordering::SeqCst);
                    }
                }
                Request::MemoryStatus => out.closed().await,
                _ => {
                    out.send(Reply::Error { message: "x".into() }).await;
                }
            }
        })
    }
}

fn fake() -> Arc<Fake> {
    Arc::new(Fake {
        disconnected: Arc::new(Notify::new()),
        seen: Mutex::new(vec![]),
        leases: AtomicUsize::new(0),
        flooded: AtomicUsize::new(0),
    })
}

fn unique_name(dir: &std::path::Path) -> String {
    // Windows pipes are global per user: make the test name unique per temp dir.
    #[cfg(windows)]
    {
        let tag = dir.file_name().unwrap().to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "");
        return control_name(dir, &format!("test-{tag}"));
    }
    #[cfg(not(windows))]
    control_name(dir, "u")
}

#[tokio::test]
async fn request_reply_roundtrip_over_local_socket() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let h = fake();
    let _srv = spawn_server(name.clone(), h.clone());
    let mut conn = connect(&name).await.expect("server listening");
    assert_eq!(request(&mut conn, &Request::Ping).await.unwrap(), Reply::Pong { version: "t".into() });
    // a second request on the same connection gets its own reply
    assert_eq!(request(&mut conn, &Request::Ping).await.unwrap(), Reply::Pong { version: "t".into() });
    assert_eq!(h.seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn no_gui_means_none_fast() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let t = Instant::now();
    assert!(connect(&name).await.is_none());
    assert!(t.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn lease_released_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let h = fake();
    let _srv = spawn_server(name.clone(), h.clone());
    let mut conn = connect(&name).await.unwrap();
    let req = Request::HeavyAcquire { expect_mb: Some(100), label: "build".into(), gate: None, holder: None };
    assert!(matches!(request(&mut conn, &req).await.unwrap(), Reply::Waiting { .. }));
    assert_eq!(next_reply(&mut conn).await.unwrap(), Reply::Granted { slot: 1 });
    let released = h.disconnected.notified();
    drop(conn);
    tokio::time::timeout(Duration::from_secs(2), released).await.expect("handler saw EOF");
}

#[tokio::test]
async fn bad_line_gets_error_reply() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let _srv = spawn_server(name.clone(), fake());
    let s = Stream::connect(socket_name(&name).unwrap()).await.unwrap();
    let (rd, mut wr) = tokio::io::split(s);
    wr.write_all(b"{\"id\":7,\"req\":{\"cmd\":\"nope\"}}\n").await.unwrap();
    let mut line = String::new();
    BufReader::new(rd).read_line(&mut line).await.unwrap();
    let f: ReplyFrame = serde_json::from_str(&line).unwrap();
    assert_eq!(f.id, 7);
    assert!(matches!(f.reply, Reply::Error { .. }));
}

#[cfg(unix)]
#[tokio::test]
async fn stale_socket_removed_and_mode_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let name = control_name(dir.path(), "u");
    // a socket file with no listener behind it
    drop(std::os::unix::net::UnixListener::bind(&name).unwrap());
    assert!(std::path::Path::new(&name).exists());
    let _srv = spawn_server(name.clone(), fake());
    let mut conn = connect(&name).await.expect("stale file replaced");
    assert!(matches!(request(&mut conn, &Request::Ping).await.unwrap(), Reply::Pong { .. }));
    let mode = std::fs::metadata(&name).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[tokio::test]
async fn app_control_handles_reminders() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let _srv = spawn_server(name.clone(), Arc::new(handler::AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }));
    let mut conn = connect(&name).await.unwrap();
    let at = chrono::Local::now() + chrono::Duration::hours(1);
    let req = Request::Remind { at, message: "m".into(), title: None, origin: Default::default() };
    let Reply::Reminder(r) = request(&mut conn, &req).await.unwrap() else { panic!() };
    let Reply::Reminders(v) = request(&mut conn, &Request::ListReminders).await.unwrap() else { panic!() };
    assert_eq!(v, vec![r.clone()]);
    let cancel = Request::CancelReminder { id: r.id.clone() };
    assert_eq!(request(&mut conn, &cancel).await.unwrap(), Reply::Ok);
    assert!(matches!(request(&mut conn, &cancel).await.unwrap(), Reply::Error { .. }));
}

#[test]
fn control_name_per_os() {
    let n = control_name(std::path::Path::new("/tmp/x"), "u");
    #[cfg(unix)]
    assert!(n.ends_with("control.sock"));
    #[cfg(windows)]
    assert_eq!(n, "adinverse-studio-u");
}

#[test]
fn cli_data_dir_uses_app_identifier() {
    let d = cli_data_dir().unwrap();
    assert!(d.ends_with(APP_IDENTIFIER));
}

async fn raw(name: &str) -> Stream {
    Stream::connect(socket_name(name).unwrap()).await.unwrap()
}

#[tokio::test]
async fn over_long_line_gets_error_then_close() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let _srv = spawn_server(name.clone(), fake());
    let (rd, mut wr) = tokio::io::split(raw(&name).await);
    tokio::spawn(async move {
        let mut big = vec![b'a'; MAX_LINE + 6 * 1024];
        big.push(b'\n');
        let _ = wr.write_all(&big).await;
        // keep the write half open: the close must come from the server
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let mut r = BufReader::new(rd);
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(2), r.read_line(&mut line)).await.unwrap().unwrap();
    let f: ReplyFrame = serde_json::from_str(&line).unwrap();
    assert_eq!(f.id, 0);
    assert!(matches!(f.reply, Reply::Error { .. }));
    line.clear();
    // EOF, or ECONNRESET on Linux because the server closed with our bytes unread
    let end = tokio::time::timeout(Duration::from_secs(2), r.read_line(&mut line)).await.unwrap();
    assert!(matches!(end, Ok(0) | Err(_)), "server closes after an over-long line: {end:?}");
}

#[tokio::test]
async fn client_rejects_over_long_reply_line() {
    let mut cursor = BufReader::new(&b"0123456789\nok\n"[..]);
    let mut buf = Vec::new();
    assert!(read_line_capped(&mut cursor, &mut buf, 5).await.is_err());
    let mut cursor = BufReader::new(&b"01234\n"[..]);
    assert_eq!(read_line_capped(&mut cursor, &mut buf, 5).await.unwrap().as_deref(), Some("01234"));
    assert_eq!(read_line_capped(&mut cursor, &mut buf, 5).await.unwrap(), None);
}

#[tokio::test]
async fn reply_queue_is_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let h = fake();
    let _srv = spawn_server(name.clone(), h.clone());
    let (rd, mut wr) = tokio::io::split(raw(&name).await);
    wr.write_all(b"{\"id\":1,\"req\":{\"cmd\":\"queueList\"}}\n").await.unwrap();
    // nobody reads: the handler stalls once the queue and the socket buffer are full
    tokio::time::sleep(Duration::from_millis(500)).await;
    let stalled = h.flooded.load(Ordering::SeqCst);
    assert!(stalled > 0 && stalled < 1000, "sent {stalled} without a reader");
    let mut r = BufReader::new(rd);
    let mut line = String::new();
    for _ in 0..1000 {
        line.clear();
        tokio::time::timeout(Duration::from_secs(5), r.read_line(&mut line)).await.unwrap().unwrap();
    }
    assert_eq!(h.flooded.load(Ordering::SeqCst), 1000);
}

#[tokio::test]
async fn in_flight_requests_capped_per_connection() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let h = fake();
    let _srv = spawn_server(name.clone(), h.clone());
    let (rd, mut wr) = tokio::io::split(raw(&name).await);
    let n = server::MAX_INFLIGHT_PER_CONN as u64 + 1;
    for id in 1..=n {
        let line = format!("{{\"id\":{id},\"req\":{{\"cmd\":\"heavyAcquire\",\"label\":\"l\"}}}}\n");
        wr.write_all(line.as_bytes()).await.unwrap();
    }
    let mut r = BufReader::new(rd);
    let mut line = String::new();
    let refused = loop {
        line.clear();
        tokio::time::timeout(Duration::from_secs(2), r.read_line(&mut line)).await.unwrap().unwrap();
        let f: ReplyFrame = serde_json::from_str(&line).unwrap();
        if let Reply::Error { .. } = f.reply {
            break f.id;
        }
    };
    assert_eq!(refused, n);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(h.leases.load(Ordering::SeqCst), server::MAX_INFLIGHT_PER_CONN);
}

#[tokio::test]
async fn client_read_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let _srv = spawn_server(name.clone(), fake());
    let mut conn = connect(&name).await.unwrap();
    let t = Instant::now();
    assert!(request_timeout(&mut conn, &Request::MemoryStatus, Duration::from_millis(200)).await.is_err());
    assert!(t.elapsed() < Duration::from_secs(1));
}

#[cfg(unix)]
#[test]
fn private_dir_is_0700() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("a/b");
    ensure_private_dir(&d).unwrap();
    assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
}

/// Real socket, real `GateService`: the lease lives exactly as long as the client's
/// connection; dropping it (client exit, crash, kill) frees the slot for the next waiter.
#[tokio::test]
async fn heavy_lease_released_on_client_disconnect() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let sample = crate::memory::Sample { at_ms: 1, avail_mb: 20_000, ..Default::default() };
    let (_tx, rx) = tokio::sync::watch::channel(sample);
    let limits = crate::memory::Limits { heavy_slots: 1, ..Default::default() };
    let gate = crate::gate::GateService::with_limits(
        rx,
        Arc::new(crate::reminders::scheduler::NullEmitter),
        dir.path().to_path_buf(),
        limits,
    );
    let _srv = spawn_server(
        name.clone(),
        Arc::new(handler::AppControl {
            reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()),
            memory: None,
            gate: Some(gate.clone()),
            queue: None,
            studio: None,
            caller_lookup: None,
            teams: None,
            favorites: None,
        }),
    );
    let acquire = Request::HeavyAcquire { expect_mb: None, label: "a".into(), gate: None, holder: None };
    let mut a = connect(&name).await.unwrap();
    assert_eq!(request(&mut a, &acquire).await.unwrap(), Reply::Granted { slot: 1 });
    let mut b = connect(&name).await.unwrap();
    assert_eq!(
        request(&mut b, &acquire).await.unwrap(),
        Reply::Waiting { reason: "slot heavy penuh (1/1)".into(), awaiting_user: false }
    );
    assert_eq!(gate.state().in_use_of(&crate::gate::GateName::heavy()), 1);
    drop(a);
    assert_eq!(next_reply(&mut b).await.unwrap(), Reply::Granted { slot: 1 });
    assert_eq!(gate.state().in_use_of(&crate::gate::GateName::heavy()), 1);
    drop(b);
    let t = Instant::now();
    while gate.state().in_use_of(&crate::gate::GateName::heavy()) != 0 {
        assert!(t.elapsed() < Duration::from_secs(5), "lease not released");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[test]
#[cfg(not(windows))]
fn legacy_name_unix() {
    let n = legacy_control_name("u").unwrap();
    assert!(n.ends_with("dev.adin.herdr-shell/control.sock"), "{n}");
}

#[tokio::test]
async fn app_control_marks_favorite_done_through_the_bridge() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let calls: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = calls.clone();
    let bridge: handler::FavoriteBridge = Arc::new(move |path: &str| {
        seen.lock().unwrap().push(path.to_string());
        if path == "/x" {
            return Err("bukan favorit: /x".into());
        }
        let fav = |session: &str, id: &str| crate::app::persist::FavSpace {
            session: session.into(),
            workspace_id: id.into(),
            label: "Kerja".into(),
            path: Some(path.into()),
            done: false,
        };
        Ok(vec![fav("s", "w1"), fav("t", "w2")])
    });
    let _srv = spawn_server(name.clone(), Arc::new(handler::AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: Some(bridge) }));
    let mut conn = connect(&name).await.unwrap();
    let frame: Request = serde_json::from_str(r#"{"cmd":"favoriteDone","path":"/r/wt"}"#).unwrap();
    match request(&mut conn, &frame).await.unwrap() {
        Reply::Json(v) => {
            assert_eq!(
                v,
                serde_json::json!({"marked": [
                    {"session": "s", "workspaceId": "w1", "label": "Kerja"},
                    {"session": "t", "workspaceId": "w2", "label": "Kerja"}
                ]})
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(*calls.lock().unwrap(), vec!["/r/wt".to_string()]);
    let bad = Request::FavoriteDone { path: "/x".into() };
    assert_eq!(request(&mut conn, &bad).await.unwrap(), Reply::Error { message: "bukan favorit: /x".into() });
}

#[tokio::test]
async fn favorite_done_without_bridge_says_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_name(dir.path());
    let _srv = spawn_server(name.clone(), Arc::new(handler::AppControl { reminders: crate::reminders::scheduler::ReminderService::headless(dir.path()), memory: None, gate: None, queue: None, studio: None, caller_lookup: None, teams: None, favorites: None }));
    let mut conn = connect(&name).await.unwrap();
    let r = request(&mut conn, &Request::FavoriteDone { path: "/r".into() }).await.unwrap();
    assert_eq!(r, Reply::Error { message: "Adinverse Studio belum berjalan".into() });
}
