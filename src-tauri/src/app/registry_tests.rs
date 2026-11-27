use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::mpsc::unbounded_channel;

use crate::notify::NotifyKind;

const NAME: &str = "hs-unit";

#[derive(Default)]
struct VecEmitter(Mutex<Vec<(String, Value)>>);
impl Emitter for VecEmitter {
    fn emit(&self, event: &str, payload: Value) {
        self.0.lock().unwrap().push((event.to_string(), payload));
    }
}
impl VecEmitter {
    fn has(&self, event: &str, f: impl Fn(&Value) -> bool) -> bool {
        self.0.lock().unwrap().iter().any(|(e, p)| e == event && f(p))
    }
    fn count(&self, event: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|(e, _)| e == event).count()
    }
}

#[derive(Default)]
struct VecNotifier(Mutex<Vec<(FocusTarget, String, String)>>, Mutex<Vec<(NotifyKind, String)>>);
impl Notifier for VecNotifier {
    fn notify(&self, n: AgentNotice) {
        self.1.lock().unwrap().push((n.kind, n.place));
        self.0.lock().unwrap().push((n.target, n.title, n.body));
    }
}

fn fixture() -> Value {
    let p = format!("{}/tests/fixtures/snapshot_small.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

struct Fake {
    _dir: tempfile::TempDir,
    sock: PathBuf,
    /// What `session.snapshot` answers; tests may change it.
    snap: Arc<Mutex<Value>>,
    snapshots: Arc<AtomicUsize>,
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    /// Delay before answering `ping`, in ms.
    ping_delay: Arc<AtomicU64>,
    /// When set, connections close without a reply.
    dead: Arc<AtomicBool>,
}

async fn fake_server() -> Fake {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("herdr.sock");
    let l = UnixListener::bind(&sock).unwrap();
    let snapshots = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let ping_delay = Arc::new(AtomicU64::new(0));
    let dead = Arc::new(AtomicBool::new(false));
    let (sn, cl, pd, dd) = (snapshots.clone(), calls.clone(), ping_delay.clone(), dead.clone());
    let snap = Arc::new(Mutex::new(fixture()));
    let sp = snap.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            if dd.load(Ordering::SeqCst) {
                continue;
            }
            let (sn, cl, sp, pd) = (sn.clone(), cl.clone(), sp.clone(), pd.clone());
            tokio::spawn(async move {
                let (rd, mut wr) = s.into_split();
                let mut line = String::new();
                if BufReader::new(rd).read_line(&mut line).await.is_err() {
                    return;
                }
                let v: Value = serde_json::from_str(&line).unwrap();
                let method = v["method"].as_str().unwrap().to_string();
                cl.lock().unwrap().push((method.clone(), v["params"].clone()));
                if method == "ping" {
                    let ms = pd.load(Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                let result = if method == "session.snapshot" {
                    sn.fetch_add(1, Ordering::SeqCst);
                    let snap = sp.lock().unwrap().clone();
                    json!({"snapshot": snap})
                } else {
                    json!({})
                };
                let reply = json!({"id": v["id"], "result": result}).to_string() + "\n";
                let _ = wr.write_all(reply.as_bytes()).await;
            });
        }
    });
    Fake { _dir: dir, sock, snap, snapshots, calls, ping_delay, dead }
}

impl Fake {
    fn set_status(&self, status: &str) {
        self.snap.lock().unwrap()["panes"][0]["agent_status"] = json!(status);
    }
}

fn registry() -> (Arc<Registry>, Arc<VecEmitter>, Arc<VecNotifier>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let em = Arc::new(VecEmitter::default());
    let no = Arc::new(VecNotifier::default());
    let bin = HerdrBin { path: "/bin/false".into(), shell: "/bin/sh".into() };
    let r = Registry::new(Some(bin), dir.path().to_path_buf(), em.clone(), no.clone());
    (r, em, no, dir)
}

async fn until(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..100 {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

/// Waits for the first snapshot, then past the replay window, so events apply.
async fn connect_settled(tx: &tokio::sync::mpsc::UnboundedSender<SubMsg>, f: &Fake) {
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) >= 1).await);
    tokio::time::sleep(REPLAY_GAP + Duration::from_millis(50)).await;
}

fn pane_status(status: &str) -> SubMsg {
    SubMsg::Event(EventEnvelope {
        event: "pane_updated".into(),
        data: json!({"pane": {"pane_id": "w1:p1", "agent_status": status}}),
    })
}

#[test]
fn disallowed_method_rejected() {
    assert_eq!(check_method("server.stop").unwrap_err(), "method tidak diizinkan");
    assert!(check_method("workspace.focus").is_ok());
    for m in ALLOWED_METHODS {
        assert!(check_method(m).is_ok());
    }
    // `pane.send_keys` sends Enter after an explorer mention.
    assert_eq!(ALLOWED_METHODS.len(), 24);
    assert!(check_method("pane.send_text").is_ok());
    assert!(check_method("pane.send_keys").is_ok());
    assert!(check_method("pane.send_input").is_err());
    let mut unique = ALLOWED_METHODS.to_vec();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), ALLOWED_METHODS.len(), "no duplicates");
}

#[test]
fn payloads_are_camel_case() {
    let t = FocusTarget { name: "s".into(), workspace_id: "w1".into(), pane_id: "w1:p1".into() };
    assert_eq!(serde_json::to_value(&t).unwrap(), json!({"name":"s","workspaceId":"w1","paneId":"w1:p1"}));
    assert_eq!(status_payload("s", Status::Stopped, None), json!({"name":"s","status":"stopped"}));
    assert_eq!(
        status_payload("s", Status::Error, Some("x".into())),
        json!({"name":"s","status":"error","message":"x"})
    );
}

#[tokio::test]
async fn connected_snapshots_and_emits_view_and_running() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.has(EV_VIEW, |p| p["name"] == NAME
        && p["view"]["workspaces"].as_array().is_some_and(|w| w.len() == 1)))
    .await);
    assert!(until(|| em.has(EV_STATUS, |p| p["status"] == "running")).await);
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn resync_bursts_are_debounced() {
    let f = fake_server().await;
    let (r, _em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 1).await);
    for _ in 0..5 {
        tx.send(SubMsg::Event(EventEnvelope { event: "tab_created".into(), data: json!({}) }))
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 1, "fires only after the debounce");
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 2);
}

/// `pane_updated` has no `state_change_seq`: a status change schedules one snapshot
/// (debounced) so the counter the unseen marker compares is fresh; other updates do not.
#[tokio::test]
async fn status_change_resyncs_once_per_burst() {
    let f = fake_server().await;
    let (r, _em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    connect_settled(&tx, &f).await;
    tx.send(SubMsg::Event(EventEnvelope {
        event: "pane_updated".into(),
        data: json!({"pane": {"pane_id": "w1:p1", "cwd": "/tmp/x"}}),
    }))
    .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 1, "no status change, no snapshot");
    tx.send(pane_status("working")).unwrap();
    tx.send(pane_status("idle")).unwrap();
    tx.send(pane_status("working")).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 1, "fires only after the debounce");
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 2).await);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(f.snapshots.load(Ordering::SeqCst), 2, "one snapshot for the burst");
}

/// Notifications follow status changes the snapshot confirms; the event only
/// triggers that snapshot.
#[tokio::test]
async fn transitions_notify_unless_pane_visible_and_window_focused() {
    let f = fake_server().await;
    let (r, em, no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    f.set_status("working");
    connect_settled(&tx, &f).await;
    assert_eq!(em.count(EV_VIEW), 1);
    f.set_status("blocked");
    tx.send(pane_status("blocked")).unwrap();
    assert!(until(|| no.0.lock().unwrap().len() == 1).await);
    {
        let n = no.0.lock().unwrap();
        let (t, title, body) = &n[0];
        assert_eq!(t, &FocusTarget { name: NAME.into(), workspace_id: "w1".into(), pane_id: "w1:p1".into() });
        assert_eq!(title, "Agent butuh kamu");
        assert_eq!(body, "hs-unit › tmp.9jKBTF11vb\nw1:p1");
        assert_eq!(no.1.lock().unwrap()[0], (NotifyKind::NeedsInput, "hs-unit › tmp.9jKBTF11vb".to_string()));
    }

    // Visible pane in focused window: suppressed.
    r.set_active_session(Some(NAME.into()));
    assert_eq!(r.window_focus_changed(true), None);
    f.set_status("working");
    tx.send(pane_status("working")).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 3).await);
    f.set_status("idle");
    tx.send(pane_status("idle")).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 4).await);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(no.0.lock().unwrap().len(), 1);

    // Same pane, window not focused: notified.
    r.window_focus_changed(false);
    f.set_status("working");
    tx.send(pane_status("working")).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 5).await);
    f.set_status("done");
    tx.send(pane_status("done")).unwrap();
    assert!(until(|| no.0.lock().unwrap().len() == 2).await);
    assert_eq!(no.0.lock().unwrap()[1].1, "Agent selesai");
}

/// herdr replays old status changes to a new subscriber: they reach the view
/// until the snapshot corrects it, but never notify.
#[tokio::test]
async fn replayed_status_events_do_not_notify() {
    let f = fake_server().await;
    let (r, em, no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    f.set_status("idle");
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) == 1).await);
    for s in ["working", "blocked", "working", "done", "working", "idle"] {
        tx.send(pane_status(s)).unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    assert!(until(|| f.snapshots.load(Ordering::SeqCst) >= 2).await);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(no.0.lock().unwrap().is_empty(), "{:?}", no.0.lock().unwrap());
    let last = em.0.lock().unwrap().iter().rev().find(|(e, _)| e == EV_VIEW).cloned().unwrap();
    assert_eq!(last.1["view"]["panes"][0]["agentStatus"], "idle");

    // A reconnect starts a new replay: the first snapshot after it is the new
    // baseline, even when the status changed while disconnected.
    f.set_status("blocked");
    tx.send(SubMsg::Disconnected).unwrap();
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.has(EV_VIEW, |p| p["view"]["panes"][0]["agentStatus"] == "blocked")).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(no.0.lock().unwrap().is_empty(), "{:?}", no.0.lock().unwrap());
}

fn focus_events(ws: &str) -> [SubMsg; 3] {
    let ev = |event: &str, data: Value| SubMsg::Event(EventEnvelope { event: event.into(), data });
    [
        ev("workspace_focused", json!({"workspace_id": ws})),
        ev("tab_focused", json!({"tab_id": format!("{ws}:t1"), "workspace_id": ws})),
        ev("pane_focused", json!({"pane_id": format!("{ws}:p1"), "workspace_id": ws})),
    ]
}

/// herdr replays old focus events (about one per 100 ms) to a new subscriber.
/// The view keeps the snapshot's focus, and unchanged snapshots are not re-sent.
#[tokio::test]
async fn replayed_focus_events_do_not_move_the_view() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.count(EV_VIEW) == 1).await);
    for ws in ["w2", "w1", "w2", "w1", "w2", "w1"] {
        for m in focus_events(ws) {
            tx.send(m).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
    let views: Vec<Value> =
        em.0.lock().unwrap().iter().filter(|(e, _)| e == EV_VIEW).map(|(_, p)| p.clone()).collect();
    assert!(views.iter().all(|p| p["view"]["focusedWorkspaceId"] == "w1"), "{views:?}");
    assert_eq!(views.len(), 1, "an unchanged snapshot is not emitted again");
    let n = f.snapshots.load(Ordering::SeqCst);
    assert!((2..=4).contains(&n), "the burst is coalesced into a few snapshots, got {n}");
}

/// A real focus change reaches the view through the snapshot it triggers.
#[tokio::test]
async fn focus_change_arrives_with_the_snapshot() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.count(EV_VIEW) == 1).await);
    f.snap.lock().unwrap()["focused_workspace_id"] = json!("w2");
    for m in focus_events("w2") {
        tx.send(m).unwrap();
    }
    assert!(until(|| em.has(EV_VIEW, |p| p["view"]["focusedWorkspaceId"] == "w2")).await);
    assert_eq!(em.count(EV_VIEW), 2);
}

#[test]
fn resync_deadline_slides_up_to_the_cap() {
    let t0 = tokio::time::Instant::now();
    let ms = Duration::from_millis;
    let mut r = Resync::default();
    assert_eq!(r.at(), None);
    r.request(t0, RESYNC_DEBOUNCE);
    assert_eq!(r.at(), Some(t0 + RESYNC_DEBOUNCE));
    r.request(t0 + ms(100), RESYNC_DEBOUNCE);
    assert_eq!(r.at(), Some(t0 + ms(100) + RESYNC_DEBOUNCE), "a new request pushes it later");
    r.request(t0 + ms(110), ms(1));
    assert_eq!(r.at(), Some(t0 + ms(100) + RESYNC_DEBOUNCE), "never earlier");
    r.request(t0 + ms(590), RESYNC_DEBOUNCE);
    assert_eq!(r.at(), Some(t0 + RESYNC_MAX_WAIT), "capped from the first request");
    r.clear();
    assert_eq!(r.at(), None);
    r.request(t0 + ms(1000), STATUS_RESYNC);
    assert_eq!(r.at(), Some(t0 + ms(1000) + STATUS_RESYNC));
}

#[tokio::test]
async fn disconnected_pings_and_reports_stopped_only_when_dead() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Disconnected).unwrap();
    assert!(until(|| f.calls.lock().unwrap().iter().any(|(m, _)| m == "ping")).await);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!em.has(EV_STATUS, |p| p["status"] == "stopped"));

    let (tx2, rx2) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), PathBuf::from("/nonexistent/h.sock"), rx2));
    tx2.send(SubMsg::Disconnected).unwrap();
    assert!(until(|| em.has(EV_STATUS, |p| p["name"] == NAME && p["status"] == "stopped")).await);
}

#[test]
fn window_focus_opens_last_notification_within_60s() {
    let (r, _em, _no, _d) = registry();
    let t = FocusTarget { name: "s".into(), workspace_id: "w1".into(), pane_id: "w1:p1".into() };
    let now = Instant::now();
    r.record_notified_at(t.clone(), now);
    assert_eq!(r.window_focus_changed_at(false, now + Duration::from_secs(1)), None);
    assert_eq!(r.window_focus_changed_at(true, now + Duration::from_secs(30)), Some(t.clone()));
    assert_eq!(r.window_focus_changed_at(true, now + Duration::from_secs(31)), None, "taken once");
    r.record_notified_at(t, now);
    assert_eq!(r.window_focus_changed_at(true, now + Duration::from_secs(61)), None);
}

#[tokio::test]
async fn focus_target_emits_and_focuses_workspace_then_pane() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    r.remember_socket(NAME, f.sock.clone());
    let t = FocusTarget { name: NAME.into(), workspace_id: "w1".into(), pane_id: "w1:p1".into() };
    r.focus_target(t).await;
    assert!(em.has(EV_FOCUS, |p| p == &json!({"name": NAME, "workspaceId": "w1", "paneId": "w1:p1"})));
    let calls = f.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            ("workspace.focus".to_string(), json!({"workspace_id": "w1"})),
            ("pane.focus".to_string(), json!({"pane_id": "w1:p1"})),
        ]
    );
}

#[tokio::test]
async fn herdr_call_rejects_before_touching_socket() {
    let (r, _em, _no, _d) = registry();
    let e = r.herdr_call("nope", "server.stop", json!({})).await.unwrap_err();
    assert_eq!(e, "method tidak diizinkan");
}

#[tokio::test]
async fn persisted_through_registry() {
    let (r, _em, _no, d) = registry();
    let mut p = r.load_persisted().await;
    assert_eq!(p, Persisted::default());
    p.open_tabs = vec!["a".into()];
    r.save_persisted(p.clone()).await.unwrap();
    assert_eq!(r.load_persisted().await, p);
    assert!(d.path().join(STATE_FILE).exists());
}

/// Fake herdr binary: `session list` (logged to `lists`) reports `NAME` running
/// on `sock`; any other invocation (the PTY client) logs to `spawns` and sleeps.
struct FakeBin {
    dir: tempfile::TempDir,
    bin: HerdrBin,
}

impl FakeBin {
    fn new(sock: &Path) -> FakeBin {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let herdr = d.join("herdr");
        std::fs::write(
            &herdr,
            format!(
                "#!/bin/sh\nif [ \"$1\" = session ] && [ \"$2\" = list ]; then\n  echo x >> {}\n  printf 'name status directory socket\\n{NAME} running {} {}\\n'\n  exit 0\nfi\necho x >> {}\nexec sleep 30\n",
                d.join("lists").display(),
                d.display(),
                sock.display(),
                d.join("spawns").display()
            ),
        )
        .unwrap();
        // Stands in for the login shell: runs the `-lic` command line.
        let shell = d.join("shell");
        std::fs::write(&shell, "#!/bin/sh\nexec /bin/sh -c \"$2\"\n").unwrap();
        for f in [&herdr, &shell] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        FakeBin { bin: HerdrBin { path: herdr, shell }, dir }
    }

    fn lists(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("lists")).map_or(0, |s| s.lines().count())
    }

    fn spawns(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("spawns")).map_or(0, |s| s.lines().count())
    }
}

fn registry_with(bin: HerdrBin) -> (Arc<Registry>, Arc<VecEmitter>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let em = Arc::new(VecEmitter::default());
    let r = Registry::new(Some(bin), dir.path().to_path_buf(), em.clone(), Arc::new(VecNotifier::default()));
    (r, em, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn detach_while_attach_pending_leaves_no_entry() {
    let f = fake_server().await;
    f.ping_delay.store(300, Ordering::SeqCst);
    let fb = FakeBin::new(&f.sock);
    let (r, _em, _d) = registry_with(fb.bin.clone());
    let r2 = r.clone();
    let pending = tokio::spawn(async move { r2.attach(NAME, 80, 24, Box::new(|_| {})).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!pending.is_finished(), "attach must still be pending");
    r.detach(NAME).await;
    pending.await.unwrap().unwrap();
    assert!(lock(&r.sessions).is_empty(), "stale attach must not insert an entry");
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_attaches_spawn_one_pty() {
    let f = fake_server().await;
    f.ping_delay.store(100, Ordering::SeqCst);
    let fb = FakeBin::new(&f.sock);
    let (r, _em, _d) = registry_with(fb.bin.clone());
    let (a, b) = (r.clone(), r.clone());
    let (ra, rb) = tokio::join!(
        tokio::spawn(async move { a.attach(NAME, 80, 24, Box::new(|_| {})).await }),
        tokio::spawn(async move { b.attach(NAME, 100, 30, Box::new(|_| {})).await }),
    );
    ra.unwrap().unwrap();
    rb.unwrap().unwrap();
    assert!(until(|| fb.spawns() >= 1).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fb.spawns(), 1);
    assert_eq!(lock(&r.sessions).len(), 1);
    // One attach: cwd lookup + ensure_running each list once. Two would list 4 times.
    assert_eq!(fb.lists(), 2, "only one attach may run ensure_running");
    r.detach(NAME).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn reattach_to_live_pty_reemits_view_and_status() {
    let f = fake_server().await;
    let fb = FakeBin::new(&f.sock);
    let (r, em, _d) = registry_with(fb.bin.clone());
    r.attach(NAME, 80, 24, Box::new(|_| {})).await.unwrap();
    // The fake socket answers events.subscribe with a plain result, so the
    // stream never connects; seed the cache as a Connected would.
    r.emit_view(NAME, &SessionView::from_snapshot(NAME, &fixture()).unwrap());
    r.emit_status(NAME, Status::Running, None);
    let mark = em.0.lock().unwrap().len();
    r.attach(NAME, 90, 30, Box::new(|_| {})).await.unwrap();
    let after: Vec<_> = em.0.lock().unwrap()[mark..].to_vec();
    assert!(after.iter().any(|(e, p)| e == EV_VIEW && p["name"] == NAME));
    assert!(after.iter().any(|(e, p)| e == EV_STATUS && p["status"] == "running"));
    assert!(until(|| fb.spawns() >= 1).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fb.spawns(), 1);
    r.detach(NAME).await;
}

#[tokio::test]
async fn disconnect_cancels_pending_resync() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.has(EV_STATUS, |p| p["status"] == "running")).await);
    f.dead.store(true, Ordering::SeqCst);
    tx.send(SubMsg::Event(EventEnvelope { event: "tab_created".into(), data: json!({}) })).unwrap();
    tx.send(SubMsg::Disconnected).unwrap();
    assert!(until(|| em.has(EV_STATUS, |p| p["status"] == "stopped")).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let last = em.0.lock().unwrap().iter().rev().find(|(e, _)| e == EV_STATUS).cloned().unwrap();
    assert_eq!(last.1["status"], "stopped", "events: {:?}", em.0.lock().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn parallel_saves_leave_valid_json() {
    let (r, _em, _no, d) = registry();
    let mut set = tokio::task::JoinSet::new();
    for i in 0..32u32 {
        let r = r.clone();
        set.spawn(async move {
            let p = Persisted { sidebar_width: 200 + i, ..Persisted::default() };
            r.save_persisted(p).await
        });
    }
    while let Some(res) = set.join_next().await {
        res.unwrap().unwrap();
    }
    let text = std::fs::read_to_string(d.path().join(STATE_FILE)).unwrap();
    let p: Persisted = serde_json::from_str(&text).unwrap();
    assert!((200..232).contains(&p.sidebar_width));
}

#[tokio::test(flavor = "multi_thread")]
async fn pty_size_follows_attach_and_resize() {
    let f = fake_server().await;
    let fb = FakeBin::new(&f.sock);
    let (r, em, _d) = registry_with(fb.bin.clone());
    r.attach(NAME, 80, 24, Box::new(|_| {})).await.unwrap();
    assert_eq!(r.pty_size_json(NAME), json!({"cols": 80, "rows": 24}));
    r.pty_resize(NAME, 120, 40).unwrap();
    assert_eq!(r.pty_size_json(NAME), json!({"cols": 120, "rows": 40}));
    r.emit_view(NAME, &SessionView::from_snapshot(NAME, &fixture()).unwrap());
    let view = em.0.lock().unwrap().iter().rev().find(|(e, _)| e == EV_VIEW).cloned().unwrap();
    assert_eq!(view.1["ptySize"], json!({"cols": 120, "rows": 40}));
    // Re-attach on the live PTY resizes it; the re-emitted view carries the new size.
    let mark = em.0.lock().unwrap().len();
    r.attach(NAME, 100, 30, Box::new(|_| {})).await.unwrap();
    let reemitted = em.0.lock().unwrap()[mark..].iter().find(|(e, _)| e == EV_VIEW).cloned().unwrap();
    assert_eq!(reemitted.1["ptySize"], json!({"cols": 100, "rows": 30}));
    r.detach(NAME).await;
    assert_eq!(r.pty_size_json(NAME), Value::Null);
}

#[test]
fn new_methods_allowed_tab_moves_not() {
    for m in [
        "workspace.rename", "tab.rename", "pane.rename", "pane.split", "pane.zoom", "pane.move",
        "pane.close", "pane.read", "layout.apply", "layout.export", "pane.send_text",
        "pane.process_info", "pane.send_keys", "workspace.move", "workspace.move_block",
    ] {
        assert!(check_method(m).is_ok(), "{m}");
    }
    // Not used by the GUI, so not reachable from it. Spaces are reordered (spec point 29).
    for m in [
        "tab.move", "server.stop", "pane.layout",
        "pane.send_input", "agent.list", "worktree.open",
    ] {
        assert!(check_method(m).is_err(), "{m}");
    }
}

fn layout_event(width: u16) -> SubMsg {
    SubMsg::Event(EventEnvelope {
        event: "layout_updated".into(),
        data: json!({"layout": {"tab_id": "w1:t1", "workspace_id": "w1", "zoomed": false,
            "focused_pane_id": "w1:p1", "area": {"x":26,"y":1,"width":width,"height":23},
            "panes": [{"pane_id": "w1:p1", "focused": true, "rect": {"x":26,"y":1,"width":width,"height":23}}],
            "splits": []}}),
    })
}

fn pane_cwd(cwd: &str) -> SubMsg {
    SubMsg::Event(EventEnvelope {
        event: "pane_updated".into(),
        data: json!({"pane": {"pane_id": "w1:p1", "cwd": cwd}}),
    })
}

/// Events at herdr's replay pace after subscribing are history: they are not
/// applied, only snapshots follow. The first event after a longer gap applies.
#[tokio::test]
async fn replay_window_events_only_resync() {
    let f = fake_server().await;
    let (r, em, _no, _d) = registry();
    let (tx, rx) = unbounded_channel();
    tokio::spawn(r.clone().run_stream(NAME.into(), f.sock.clone(), rx));
    tx.send(SubMsg::Connected).unwrap();
    assert!(until(|| em.count(EV_VIEW) == 1).await);
    let first = em.0.lock().unwrap()[0].1.clone();
    for m in [pane_cwd("/old/a"), pane_status("working"), layout_event(99), pane_cwd("/old/b"),
        pane_status("blocked"), layout_event(98), pane_status("idle")]
    {
        tx.send(m).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
    let views: Vec<Value> =
        em.0.lock().unwrap().iter().filter(|(e, _)| e == EV_VIEW).map(|(_, p)| p.clone()).collect();
    assert!(views.iter().all(|p| p == &first), "{views:?}");
    let n = f.snapshots.load(Ordering::SeqCst);
    assert!(n >= 2, "the replay schedules snapshots");

    // After the gap, an event applies at once, without a snapshot.
    tx.send(layout_event(77)).unwrap();
    assert!(until(|| em.has(EV_VIEW, |p| p["view"]["layout"]["area"]["width"] == 77
        && p["view"]["layoutArea"]["width"] == 77))
    .await);
    assert_eq!(f.snapshots.load(Ordering::SeqCst), n);
    tx.send(pane_cwd("/new")).unwrap();
    assert!(until(|| em.has(EV_VIEW, |p| p["view"]["panes"][0]["cwd"] == "/new")).await);
    assert_eq!(f.snapshots.load(Ordering::SeqCst), n);
}

#[test]
fn known_paths_come_from_emitted_views() {
    let (r, _em, _no, _d) = registry();
    assert!(r.known_paths().is_empty());
    let mut snap = fixture();
    snap["workspaces"][0]["worktree"] = json!({"checkout_path": "/k/wt", "is_linked_worktree": true,
        "repo_key": "k", "repo_name": "k", "repo_root": "/k/main"});
    snap["panes"][0]["cwd"] = json!("/k/cwd");
    let view = SessionView::from_snapshot(NAME, &snap).unwrap();
    r.emit_view(NAME, &view);
    let paths = r.known_paths();
    for p in ["/k/wt", "/k/main", "/k/cwd"] {
        assert!(paths.contains(&PathBuf::from(p)), "{p}");
    }
}

#[test]
fn fs_watch_clear_needs_no_known_root() {
    let (r, _em, _d) = registry_with(HerdrBin { path: "/bin/false".into(), shell: "/bin/sh".into() });
    // No watcher yet: a no-op.
    r.fs_watch_clear(0);
    // An unknown root is refused by set, but clear still works.
    assert!(r.fs_watch_set("/definitely/not/a/space", vec![], vec![]).is_err());
    r.fs_watch_clear(0);
}

#[test]
fn stale_fs_watch_clear_keeps_newer_watch() {
    let (r, _em, d) = registry_with(HerdrBin { path: "/bin/false".into(), shell: "/bin/sh".into() });
    let space = d.path().join("space");
    std::fs::create_dir_all(&space).unwrap();
    let root = space.to_string_lossy().into_owned();
    lock(&r.last_view).insert("s".into(), json!({"view": {"workspaces": [], "panes": [{"cwd": root}]}}));
    let watch_root = || lock(&r.explorer_watch).clone().and_then(|w| w.root());
    let old = r.fs_watch_set(&root, vec![], vec!["".into()]).unwrap();
    let new = r.fs_watch_set(&root, vec![], vec!["".into()]).unwrap();
    assert!(new.token > old.token);
    r.fs_watch_clear(old.token);
    assert!(watch_root().is_some(), "late clear of an older set must not drop the newer watch");
    r.fs_watch_clear(new.token);
    assert!(watch_root().is_none());
}

/// The replay window ends at a gap, after 60 s, or after 600 held-back events.
/// The clock is driven by hand: every call gets an explicit instant.
#[test]
fn replay_window_is_bounded() {
    let ms = Duration::from_millis;
    let t0 = tokio::time::Instant::now();

    let mut w = ReplayWindow::closed();
    assert!(!w.holds(t0), "closed: nothing is held");

    // A gap longer than 250 ms ends it, for good.
    w.open(t0);
    assert!(w.holds(t0 + ms(100)));
    assert!(!w.holds(t0 + ms(401)));
    assert!(!w.holds(t0 + ms(450)));

    // Events every 10 ms without end: 600 are held, the 601st applies.
    w.open(t0);
    for i in 1..=600u64 {
        assert!(w.holds(t0 + ms(10 * i)), "event {i}");
    }
    assert!(!w.holds(t0 + ms(6010)));

    // Every 200 ms (under 600 events, never a gap): ends at 60 s.
    w.open(t0);
    let mut t = t0;
    let mut held = 0;
    loop {
        t += ms(200);
        if !w.holds(t) {
            break;
        }
        held += 1;
    }
    assert_eq!(t - t0, Duration::from_secs(60));
    assert_eq!(held, 299);

    // A snapshot restarts the gap timer.
    w.open(t0);
    w.touch(t0 + ms(200));
    assert!(w.holds(t0 + ms(400)));
}

#[test]
fn queue_panes_use_snapshot_status() {
    let snap = fixture();
    let confirmed = SessionView::from_snapshot(NAME, &snap).unwrap();
    let mut view = confirmed.clone();
    let id = view.panes[0].id.clone();
    let before = confirmed.panes[0].agent_status;
    let other = if before == AgentStatus::Working { AgentStatus::Idle } else { AgentStatus::Working };
    // An event-applied status change waits for the snapshot that confirms it.
    view.panes[0].agent_status = other;
    let mut fresh = view.panes[0].clone();
    fresh.id = "pane-not-in-snapshot".into();
    fresh.agent_status = AgentStatus::Blocked;
    view.panes.push(fresh);
    let got = snapshot_backed_panes(&view, Some(&confirmed));
    assert_eq!(got[0], (id.clone(), before));
    // A pane no snapshot has seen yet keeps its event status.
    assert_eq!(got.last().unwrap(), &("pane-not-in-snapshot".to_string(), AgentStatus::Blocked));
    // Without a snapshot the view is all there is.
    assert_eq!(snapshot_backed_panes(&view, None)[0], (id, other));
}
