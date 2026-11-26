use herdr_shell_lib::app::{Emitter, FocusTarget, Notifier, Registry};
use herdr_shell_lib::herdr::{HerdrBin, ensure_running, resolve_bin};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn cli(bin: &HerdrBin, args: &[&str], cwd: &std::path::Path) {
    let mut c = std::process::Command::new(&bin.path);
    c.args(args).current_dir(cwd);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("HERDR_") {
            c.env_remove(k);
        }
    }
    let _ = c.output();
}

struct SessionGuard {
    reg: Option<Arc<Registry>>,
    bin: HerdrBin,
    name: String,
    cwd: std::path::PathBuf,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        // Detach first: a live attached client could restart the server.
        if let Some(r) = self.reg.take() {
            let name = self.name.clone();
            // Drop runs inside the test runtime; detach on a separate one.
            std::thread::spawn(move || {
                tokio::runtime::Runtime::new().unwrap().block_on(r.detach(&name))
            })
            .join()
            .unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
        cli(&self.bin, &["session", "stop", &self.name], &self.cwd);
        cli(&self.bin, &["session", "delete", &self.name], &self.cwd);
    }
}

#[derive(Default)]
struct VecEmitter(Mutex<Vec<(String, Value)>>);
impl Emitter for VecEmitter {
    fn emit(&self, event: &str, payload: Value) {
        self.0.lock().unwrap().push((event.to_string(), payload));
    }
}

struct NoNotify;
impl Notifier for NoNotify {
    fn notify(&self, _: FocusTarget, _: String, _: String) {}
}

async fn wait_for(em: &VecEmitter, since: usize, limit: Duration, f: impl Fn(&str, &Value) -> bool) -> Option<Duration> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if em.0.lock().unwrap().iter().skip(since).any(|(e, p)| f(e, p)) {
            return Some(start.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_registry_attach_stop_restart() {
    let bin = resolve_bin().expect("herdr binary");
    let name = format!("hs-test-reg-{}", std::process::id());
    let tmp = tempfile::tempdir().unwrap();
    let em = Arc::new(VecEmitter::default());
    let reg = Registry::new(Some(bin.clone()), tmp.path().join("data"), em.clone(), Arc::new(NoNotify));
    let _guard = SessionGuard { reg: Some(reg.clone()), bin: bin.clone(), name: name.clone(), cwd: tmp.path().into() };
    let t0 = Instant::now();
    let bytes = Arc::new(Mutex::new(0usize));
    let b = bytes.clone();
    reg.attach(&name, 100, 30, Box::new(move |d| *b.lock().unwrap() += d.len())).await.expect("attach");
    eprintln!("attach returned after {:?}", t0.elapsed());

    let n = name.clone();
    let got = wait_for(&em, 0, Duration::from_secs(10), |e, p| {
        e == "session-view"
            && p["name"] == n.as_str()
            && p["view"]["workspaces"].as_array().is_some_and(|w| !w.is_empty())
    })
    .await;
    assert!(got.is_some(), "no session-view: {:?}", em.0.lock().unwrap());
    assert!(wait_for(&em, 0, Duration::from_secs(5), |e, p| e == "session-status" && p["status"] == "running").await.is_some());
    eprintln!("view+running after {:?}", t0.elapsed());
    let start = Instant::now();
    while *bytes.lock().unwrap() == 0 && start.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    eprintln!("pty bytes {} after {:?}", *bytes.lock().unwrap(), t0.elapsed());
    assert!(*bytes.lock().unwrap() > 0, "PTY produced no output");

    // Reattach to the live PTY only swaps the sink.
    reg.attach(&name, 120, 40, Box::new(|_| {})).await.expect("reattach");

    let mark = em.0.lock().unwrap().len();
    cli(&bin, &["session", "stop", &name], tmp.path());
    let stopped = wait_for(&em, mark, Duration::from_secs(3), |e, p| e == "session-status" && p["status"] == "stopped").await;
    assert!(stopped.is_some(), "no stopped within 3 s: {:?}", &em.0.lock().unwrap()[mark..]);
    eprintln!("stopped after {:?}", stopped.unwrap());

    let mark = em.0.lock().unwrap().len();
    ensure_running(&bin, &name, tmp.path()).await.expect("restart");
    let running = wait_for(&em, mark, Duration::from_secs(10), |e, p| e == "session-status" && p["status"] == "running").await;
    assert!(running.is_some(), "no running after restart: {:?}", &em.0.lock().unwrap()[mark..]);
    eprintln!("running after {:?}", running.unwrap());

    reg.detach(&name).await;
}

/// Key -> first PTY output through `Registry::pty_write`, with a real herdr
/// client in a throwaway session. Prints p50/p95; asserts only a loose bound.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_keystroke_latency() {
    let bin = resolve_bin().expect("herdr binary");
    let name = format!("hs-test-lat-{}", std::process::id());
    let tmp = tempfile::tempdir().unwrap();
    let em = Arc::new(VecEmitter::default());
    let reg = Registry::new(Some(bin.clone()), tmp.path().join("data"), em.clone(), Arc::new(NoNotify));
    let _guard = SessionGuard { reg: Some(reg.clone()), bin: bin.clone(), name: name.clone(), cwd: tmp.path().into() };
    let seen: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let s = seen.clone();
    reg.attach(&name, 120, 40, Box::new(move |_| {
        let mut g = s.lock().unwrap();
        if g.is_none() {
            *g = Some(Instant::now());
        }
    }))
    .await
    .expect("attach");
    assert!(wait_for(&em, 0, Duration::from_secs(10), |e, p| e == "session-status" && p["status"] == "running").await.is_some());
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let mut lat = Vec::new();
    for i in 0..60 {
        *seen.lock().unwrap() = None;
        let t0 = Instant::now();
        reg.pty_write(&name, "x".into()).await.unwrap();
        let wrote = t0.elapsed();
        let start = Instant::now();
        while seen.lock().unwrap().is_none() && start.elapsed() < Duration::from_secs(1) {
            tokio::time::sleep(Duration::from_micros(100)).await;
        }
        let first = seen.lock().unwrap().map(|t| t - t0);
        if i >= 10 {
            lat.push((wrote, first.unwrap_or(Duration::from_secs(1))));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    reg.pty_write(&name, "\u{15}".into()).await.unwrap();
    let pct = |v: &mut Vec<Duration>, q: f64| {
        v.sort();
        v[((v.len() as f64 - 1.0) * q) as usize]
    };
    let mut w: Vec<_> = lat.iter().map(|l| l.0).collect();
    let mut f: Vec<_> = lat.iter().map(|l| l.1).collect();
    eprintln!(
        "pty_write returns: p50 {:?} p95 {:?}; key -> first output: p50 {:?} p95 {:?}",
        pct(&mut w, 0.5),
        pct(&mut w, 0.95),
        pct(&mut f, 0.5),
        pct(&mut f, 0.95)
    );
    assert!(pct(&mut f, 0.5) < Duration::from_millis(50));
    reg.detach(&name).await;
}
