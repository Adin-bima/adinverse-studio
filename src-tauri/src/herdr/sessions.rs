use super::binary::HerdrBin;
use super::error::HerdrError;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Running,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionInfo {
    pub name: String,
    pub status: SessionStatus,
    pub dir: PathBuf,
    pub socket: PathBuf,
}

pub fn parse_session_list(stdout: &str) -> Vec<SessionInfo> {
    stdout
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 {
                return None;
            }
            let status = match cols[1] {
                "running" => SessionStatus::Running,
                "stopped" => SessionStatus::Stopped,
                _ => return None,
            };
            Some(SessionInfo {
                name: cols[0].to_string(),
                status,
                dir: PathBuf::from(cols[2..cols.len() - 1].join(" ")),
                socket: PathBuf::from(cols[cols.len() - 1]),
            })
        })
        .collect()
}

pub fn config_dir(sessions: &[SessionInfo]) -> Option<PathBuf> {
    sessions.iter().find(|s| s.name == "default").map(|s| s.dir.clone())
}

pub async fn list_sessions(bin: &HerdrBin) -> Result<Vec<SessionInfo>, HerdrError> {
    let mut cmd = tokio::process::Command::new(&bin.path);
    cmd.args(["session", "list"])
        .env_clear_herdr()
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().await?;
    if !out.status.success() {
        return Err(HerdrError::Protocol(format!(
            "session list failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(parse_session_list(&String::from_utf8_lossy(&out.stdout)))
}

trait EnvClearHerdr {
    fn env_clear_herdr(&mut self) -> &mut Self;
}

impl EnvClearHerdr for tokio::process::Command {
    fn env_clear_herdr(&mut self) -> &mut Self {
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("HERDR_") {
                self.env_remove(k);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST_FIXTURE: &str = "name                 status   directory   socket\n\
        default              stopped  /h/.config/herdr  /h/.config/herdr/herdr.sock\n\
        work-23-nov       running  /h/s/work-23-nov /h/s/work-23-nov/herdr.sock\n";

    #[test]
    fn parses_session_list_plain() {
        let v = parse_session_list(LIST_FIXTURE);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].name, "work-23-nov");
        assert!(matches!(v[1].status, SessionStatus::Running));
        assert_eq!(v[1].socket, PathBuf::from("/h/s/work-23-nov/herdr.sock"));
    }

    #[test]
    fn config_dir_is_default_session_dir() {
        let v = parse_session_list(LIST_FIXTURE);
        assert_eq!(config_dir(&v), Some(PathBuf::from("/h/.config/herdr")));
    }

    #[test]
    fn parses_windows_pipe_socket() {
        let v = parse_session_list("name status directory socket\nwork running C:\\Users\\u\\AppData\\herdr\\sessions\\work \\\\.\\pipe\\herdr-work\n");
        assert_eq!(v[0].socket, PathBuf::from(r"\\.\pipe\herdr-work"));
    }

    #[test]
    fn status_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&SessionStatus::Running).unwrap(), "\"running\"");
    }
}
