use super::binary::HerdrBin;
use super::error::HerdrError;
use super::rpc::call;
use super::sessions::{SessionInfo, SessionStatus, list_sessions};
use portable_pty::{PtySize, native_pty_system};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(100);
const START_DEADLINE: Duration = Duration::from_secs(10);

pub fn validate_new_name(name: &str, existing: &[SessionInfo]) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        return Err("Nama hanya boleh huruf kecil, angka, dan -".into());
    }
    if name.starts_with('-') {
        return Err("Nama tidak boleh diawali -".into());
    }
    if existing.iter().any(|s| s.name == name) {
        return Err("Session dengan nama ini sudah ada".into());
    }
    Ok(())
}

async fn live_socket(bin: &HerdrBin, name: &str) -> Option<PathBuf> {
    let list = list_sessions(bin).await.ok()?;
    let row = list.iter().find(|s| s.name == name)?;
    if row.status != SessionStatus::Running {
        return None;
    }
    call(&row.socket, "ping", json!({})).await.ok()?;
    Some(row.socket.clone())
}

pub async fn ensure_running(
    bin: &HerdrBin,
    name: &str,
    cwd: &Path,
) -> Result<PathBuf, HerdrError> {
    if let Some(sock) = live_socket(bin, name).await {
        return Ok(sock);
    }

    let client = {
        let bin = bin.clone();
        let name = name.to_string();
        let cwd = cwd.to_path_buf();
        tokio::task::spawn_blocking(move || spawn_client(&bin, &name, &cwd))
            .await
            .map_err(|e| HerdrError::Protocol(format!("spawn task failed: {e}")))??
    };

    let started = Instant::now();
    let mut result = Err(HerdrError::Timeout);
    while started.elapsed() < START_DEADLINE {
        if let Some(sock) = live_socket(bin, name).await {
            result = Ok(sock);
            break;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }

    tokio::task::spawn_blocking(move || drop(client))
        .await
        .map_err(|e| HerdrError::Protocol(format!("client cleanup failed: {e}")))?;
    result
}

/// Throwaway client in a PTY; dropping it kills and reaps the child.
struct Client {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn proto_err<E: std::fmt::Display>(e: E) -> HerdrError {
    HerdrError::Protocol(e.to_string())
}

fn spawn_client(bin: &HerdrBin, name: &str, cwd: &Path) -> Result<Client, HerdrError> {
    let pty = native_pty_system()
        .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
        .map_err(proto_err)?;
    let cmd = bin.login_command(&["--session", name], cwd);
    let child = pty.slave.spawn_command(cmd).map_err(proto_err)?;
    drop(pty.slave);
    // From here on, every early return drops `client`, which kills and reaps the child.
    let client = Client { child, _master: pty.master };
    let mut reader = client._master.try_clone_reader().map_err(proto_err)?;
    // Drain output so the client never blocks on a full PTY buffer.
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = std::io::Read::read(&mut reader, &mut buf) {
            if n == 0 {
                break;
            }
        }
    });
    Ok(client)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_names() {
        let ex = vec![SessionInfo {
            name: "alpha".into(),
            status: SessionStatus::Running,
            dir: "/".into(),
            socket: "/s".into(),
        }];
        assert!(validate_new_name("proj-27-nov", &ex).is_ok());
        assert_eq!(
            validate_new_name("Proj 27", &ex).unwrap_err(),
            "Nama hanya boleh huruf kecil, angka, dan -"
        );
        assert_eq!(validate_new_name("-x", &ex).unwrap_err(), "Nama tidak boleh diawali -");
        assert_eq!(
            validate_new_name("alpha", &ex).unwrap_err(),
            "Session dengan nama ini sudah ada"
        );
    }
}
