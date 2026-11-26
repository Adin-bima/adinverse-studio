use super::error::HerdrError;
use super::rpc::connect;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

pub const DEFAULT_SUBSCRIPTIONS: &[&str] = &[
    "workspace.created",
    "workspace.updated",
    "workspace.renamed",
    "workspace.moved",
    "workspace.reordered",
    "workspace.closed",
    "workspace.focused",
    "worktree.created",
    "worktree.opened",
    "worktree.removed",
    "tab.created",
    "tab.closed",
    "tab.focused",
    "tab.renamed",
    "tab.moved",
    "pane.created",
    "pane.closed",
    "pane.updated",
    "pane.focused",
    "pane.moved",
    "pane.exited",
    "layout.updated",
];

#[derive(Debug, Clone, PartialEq)]
pub struct EventEnvelope {
    pub event: String,
    pub data: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamItem {
    Started,
    Event(EventEnvelope),
    Error { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SubMsg {
    Connected,
    Event(EventEnvelope),
    Disconnected,
}

pub fn parse_stream_line(line: &str) -> Result<StreamItem, HerdrError> {
    let v: Value =
        serde_json::from_str(line.trim()).map_err(|e| HerdrError::Protocol(e.to_string()))?;
    if let Some(ev) = v.get("event").and_then(Value::as_str) {
        return Ok(StreamItem::Event(EventEnvelope {
            event: ev.to_string(),
            data: v.get("data").cloned().unwrap_or(Value::Null),
        }));
    }
    if let Some(err) = v.get("error") {
        return Ok(StreamItem::Error {
            code: err.get("code").and_then(Value::as_str).unwrap_or("").into(),
            message: err.get("message").and_then(Value::as_str).unwrap_or("").into(),
        });
    }
    if v.get("result").and_then(|r| r.get("type")).and_then(Value::as_str)
        == Some("subscription_started")
    {
        return Ok(StreamItem::Started);
    }
    Err(HerdrError::Protocol(format!("unrecognized stream line: {}", line.trim())))
}

/// One connection lifetime. Returns whether `Connected` was sent.
async fn run_once(
    sock: &PathBuf,
    tx: &UnboundedSender<SubMsg>,
    first_line_timeout: Duration,
) -> bool {
    let Ok(stream) = connect(sock).await else { return false };
    let (rd, mut wr) = tokio::io::split(stream);
    let subs: Vec<Value> = DEFAULT_SUBSCRIPTIONS.iter().map(|t| json!({"type": t})).collect();
    let req = json!({"id": "sub", "method": "events.subscribe", "params": {"subscriptions": subs}});
    let mut line = req.to_string();
    line.push('\n');
    if wr.write_all(line.as_bytes()).await.is_err() || wr.flush().await.is_err() {
        return false;
    }
    let mut lines = BufReader::new(rd).lines();
    let mut connected = false;
    loop {
        let next = if connected {
            lines.next_line().await
        } else {
            match tokio::time::timeout(first_line_timeout, lines.next_line()).await {
                Ok(r) => r,
                Err(_) => break,
            }
        };
        let Ok(Some(l)) = next else { break };
        match parse_stream_line(&l) {
            Ok(StreamItem::Started) => {
                connected = true;
                if tx.send(SubMsg::Connected).is_err() {
                    return true;
                }
            }
            Ok(StreamItem::Event(e)) => {
                if tx.send(SubMsg::Event(e)).is_err() {
                    return connected;
                }
            }
            Ok(StreamItem::Error { .. }) | Err(_) => break,
        }
    }
    connected
}

const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(5);

pub fn spawn_subscription(sock: PathBuf, tx: UnboundedSender<SubMsg>) -> JoinHandle<()> {
    spawn_subscription_with(sock, tx, FIRST_LINE_TIMEOUT)
}

fn spawn_subscription_with(
    sock: PathBuf,
    tx: UnboundedSender<SubMsg>,
    first_line_timeout: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(250);
        let mut announced_down = false;
        loop {
            if tx.is_closed() {
                return;
            }
            let connected = run_once(&sock, &tx, first_line_timeout).await;
            if connected {
                backoff = Duration::from_millis(250);
                announced_down = false;
            }
            if !announced_down {
                if tx.send(SubMsg::Disconnected).is_err() {
                    return;
                }
                announced_down = true;
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(5));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stream_started_event_and_error() {
        assert!(matches!(
            parse_stream_line(r#"{"id":"x","result":{"type":"subscription_started"}}"#).unwrap(),
            StreamItem::Started
        ));
        match parse_stream_line(
            r#"{"data":{"type":"workspace_focused","workspace_id":"w3P"},"event":"workspace_focused"}"#,
        )
        .unwrap()
        {
            StreamItem::Event(e) => {
                assert_eq!(e.event, "workspace_focused");
                assert_eq!(e.data["workspace_id"], "w3P");
            }
            _ => panic!(),
        }
        assert!(matches!(
            parse_stream_line(r#"{"id":"","error":{"code":"invalid_request","message":"m"}}"#)
                .unwrap(),
            StreamItem::Error { .. }
        ));
    }

    #[test]
    fn garbage_line_is_protocol_error() {
        assert!(matches!(parse_stream_line("nope"), Err(HerdrError::Protocol(_))));
    }

    #[test]
    fn default_subs_exclude_pane_agent_status() {
        assert_eq!(DEFAULT_SUBSCRIPTIONS.len(), 22);
        assert!(!DEFAULT_SUBSCRIPTIONS.contains(&"pane.agent_status_changed"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn subscription_connects_streams_and_disconnects_once() {
        use tokio::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.sock");
        let l = UnixListener::bind(&path).unwrap();
        tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let (rd, mut wr) = s.into_split();
            let mut r = BufReader::new(rd);
            let mut req = String::new();
            r.read_line(&mut req).await.unwrap();
            let v: Value = serde_json::from_str(&req).unwrap();
            assert_eq!(v["method"], "events.subscribe");
            assert_eq!(v["params"]["subscriptions"].as_array().unwrap().len(), 22);
            wr.write_all(b"{\"id\":\"sub\",\"result\":{\"type\":\"subscription_started\"}}\n{\"event\":\"tab.created\",\"data\":{\"a\":1}}\n").await.unwrap();
            // drop closes the connection; listener then dropped too
        });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let h = spawn_subscription(path, tx);
        let t = Duration::from_secs(3);
        assert_eq!(tokio::time::timeout(t, rx.recv()).await.unwrap().unwrap(), SubMsg::Connected);
        match tokio::time::timeout(t, rx.recv()).await.unwrap().unwrap() {
            SubMsg::Event(e) => assert_eq!(e.event, "tab.created"),
            m => panic!("{m:?}"),
        }
        assert_eq!(tokio::time::timeout(t, rx.recv()).await.unwrap().unwrap(), SubMsg::Disconnected);
        h.abort();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn no_listener_sends_single_disconnected() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let h = spawn_subscription(dir.path().join("none.sock"), tx);
        let m = tokio::time::timeout(Duration::from_secs(1), rx.recv()).await.unwrap().unwrap();
        assert_eq!(m, SubMsg::Disconnected);
        assert!(tokio::time::timeout(Duration::from_millis(900), rx.recv()).await.is_err());
        h.abort();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn silent_server_times_out_to_disconnected() {
        use tokio::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.sock");
        let l = UnixListener::bind(&path).unwrap();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((s, _)) = l.accept().await {
                held.push(s);
            }
        });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let h = spawn_subscription_with(path, tx, Duration::from_millis(300));
        let m = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await.unwrap().unwrap();
        assert_eq!(m, SubMsg::Disconnected);
        h.abort();
    }
}
