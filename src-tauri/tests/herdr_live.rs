use adinverse_studio_lib::herdr::{HerdrBin, SessionStatus, call, ensure_running, list_sessions, resolve_bin};
use portable_pty::{PtySize, native_pty_system};
use serde_json::json;
use std::time::Duration;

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

#[tokio::test]
#[ignore]
async fn live_session_roundtrip() {
    let bin = resolve_bin().expect("herdr binary");
    let name = format!("hs-test-{}", std::process::id());
    let tmp = tempfile::tempdir().unwrap();

    let pty = native_pty_system()
        .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
        .unwrap();
    let cmd = bin.login_command(&["--session", &name], tmp.path());
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = std::io::Read::read(&mut reader, &mut buf) {
            if n == 0 {
                break;
            }
        }
    });

    let mut sock = None;
    for _ in 0..50 {
        if let Ok(list) = list_sessions(&bin).await {
            if let Some(s) = list.iter().find(|s| s.name == name) {
                sock = Some(s.socket.clone());
            }
        }
        if let Some(s) = &sock {
            if let Ok(r) = call(s, "ping", json!({})).await {
                assert_eq!(r["protocol"], 19, "ping result: {r}");
                let snap = call(s, "session.snapshot", json!({})).await.unwrap();
                assert!(snap.to_string().contains("workspaces"), "snapshot: {snap}");
                let _ = child.kill();
                cli(&bin, &["session", "stop", &name], tmp.path());
                cli(&bin, &["session", "delete", &name], tmp.path());
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = child.kill();
    cli(&bin, &["session", "stop", &name], tmp.path());
    cli(&bin, &["session", "delete", &name], tmp.path());
    panic!("session {name} never answered ping");
}

struct SessionGuard {
    bin: HerdrBin,
    name: String,
    cwd: std::path::PathBuf,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        cli(&self.bin, &["session", "stop", &self.name], &self.cwd);
        cli(&self.bin, &["session", "delete", &self.name], &self.cwd);
    }
}

/// Live client processes spawned by this test process (the herdr server
/// daemon detaches and is re-parented, so it never matches).
fn client_pids(name: &str) -> Vec<String> {
    let me = std::process::id().to_string();
    let out = std::process::Command::new("ps")
        .args(["-eo", "pid,ppid,args"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains(&format!("--session {name}")))
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid = it.next()?;
            (it.next()? == me).then(|| pid.to_string())
        })
        .collect()
}

#[tokio::test]
#[ignore]
async fn live_ensure_running_starts_and_detaches() {
    let bin = resolve_bin().expect("herdr binary");
    let name = format!("hs-test-start-{}", std::process::id());
    let tmp = tempfile::tempdir().unwrap();
    let _guard = SessionGuard { bin: bin.clone(), name: name.clone(), cwd: tmp.path().into() };

    let sock = ensure_running(&bin, &name, tmp.path()).await.expect("ensure_running");
    let r = call(&sock, "ping", json!({})).await.expect("ping");
    assert_eq!(r["protocol"], 19, "ping result: {r}");
    let pids = client_pids(&name);
    assert!(pids.is_empty(), "throwaway client still alive: {pids:?}");

    let list = list_sessions(&bin).await.unwrap();
    let row = list.iter().find(|s| s.name == name).expect("session row");
    assert_eq!(row.status, SessionStatus::Running);

    let again = ensure_running(&bin, &name, tmp.path()).await.unwrap();
    assert_eq!(again, sock);
}
