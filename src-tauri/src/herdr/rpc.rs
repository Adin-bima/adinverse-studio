use super::error::HerdrError;
use interprocess::local_socket::{
    GenericFilePath, ToFsName, tokio::Stream, traits::tokio::Stream as _,
};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) async fn connect(sock: &Path) -> Result<Stream, HerdrError> {
    let name = sock.to_fs_name::<GenericFilePath>()?;
    Ok(Stream::connect(name).await?)
}

pub async fn call(sock: &Path, method: &str, params: Value) -> Result<Value, HerdrError> {
    tokio::time::timeout(Duration::from_secs(5), call_inner(sock, method, params))
        .await
        .map_err(|_| HerdrError::Timeout)?
}

async fn call_inner(sock: &Path, method: &str, params: Value) -> Result<Value, HerdrError> {
    let stream = connect(sock).await?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).to_string();
    let (rd, mut wr) = tokio::io::split(stream);
    let mut line = serde_json::to_string(&json!({"id": id, "method": method, "params": params}))
        .map_err(|e| HerdrError::Protocol(e.to_string()))?;
    line.push('\n');
    wr.write_all(line.as_bytes()).await?;
    wr.flush().await?;
    let mut reader = BufReader::new(rd);
    let mut resp = String::new();
    if reader.read_line(&mut resp).await? == 0 {
        return Err(HerdrError::Protocol("connection closed without response".into()));
    }
    parse_response(&resp)
}

fn parse_response(line: &str) -> Result<Value, HerdrError> {
    let v: Value =
        serde_json::from_str(line.trim()).map_err(|e| HerdrError::Protocol(e.to_string()))?;
    if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
        return Err(HerdrError::Api {
            code: err.get("code").and_then(Value::as_str).unwrap_or("").into(),
            message: err.get("message").and_then(Value::as_str).unwrap_or("").into(),
        });
    }
    v.get("result")
        .cloned()
        .ok_or_else(|| HerdrError::Protocol("response has neither result nor error".into()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    async fn serve_once(reply: &'static str) -> (tempfile::TempDir, std::path::PathBuf) {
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
            assert_eq!(v["method"], "ping");
            wr.write_all(reply.as_bytes()).await.unwrap();
        });
        (dir, path)
    }

    #[tokio::test]
    async fn rpc_error_maps_to_api_error() {
        let (_d, p) = serve_once("{\"id\":\"1\",\"error\":{\"code\":\"not_found\",\"message\":\"no\"}}\n").await;
        match call(&p, "ping", json!({})).await {
            Err(HerdrError::Api { code, message }) => {
                assert_eq!(code, "not_found");
                assert_eq!(message, "no");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn rpc_returns_result() {
        let (_d, p) = serve_once("{\"id\":\"1\",\"result\":{\"protocol\":19}}\n").await;
        let r = call(&p, "ping", json!({})).await.unwrap();
        assert_eq!(r["protocol"], 19);
    }

    #[tokio::test]
    async fn rpc_null_error_is_ignored() {
        let (_d, p) = serve_once("{\"id\":\"1\",\"error\":null,\"result\":{\"ok\":true}}\n").await;
        assert_eq!(call(&p, "ping", json!({})).await.unwrap()["ok"], true);
    }

    #[tokio::test]
    async fn rpc_missing_socket_is_io_error() {
        let r = call(Path::new("/nonexistent/x.sock"), "ping", json!({})).await;
        assert!(matches!(r, Err(HerdrError::Io(_))));
    }
}
