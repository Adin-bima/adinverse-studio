use super::proto::{Reply, ReplyFrame, Request, RequestFrame};
use super::{MAX_LINE, read_line_capped, same_user, socket_name};
use interprocess::local_socket::{tokio::Stream, traits::tokio::Stream as _};
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader, ReadHalf, WriteHalf};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// Wait for a reply used by `request`/`next_reply`. `HeavyAcquire` and `WaitCapacity`
/// callers pass their own, longer timeout to the `_timeout` variants.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// Open connection to the GUI. Dropping it closes the connection, which releases any
/// lease (heavy slot) held through it.
pub struct ControlConn {
    reader: BufReader<ReadHalf<Stream>>,
    writer: WriteHalf<Stream>,
    buf: Vec<u8>,
    next_id: u64,
    pending: u64,
}

/// `None` when no GUI is listening (or the listener runs as another user).
pub async fn connect(name: &str) -> Option<ControlConn> {
    let sock = socket_name(name).ok()?;
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, Stream::connect(sock)).await.ok()?.ok()?;
    if !same_user(&stream) {
        return None;
    }
    let (rd, wr) = tokio::io::split(stream);
    Some(ControlConn { reader: BufReader::new(rd), writer: wr, buf: Vec::new(), next_id: 1, pending: 0 })
}

/// Sends `req` and returns its first reply, waiting at most `DEFAULT_TIMEOUT`. Later
/// replies (after `Waiting`) come from `next_reply`.
pub async fn request(conn: &mut ControlConn, req: &Request) -> Result<Reply, String> {
    request_timeout(conn, req, DEFAULT_TIMEOUT).await
}

pub async fn request_timeout(conn: &mut ControlConn, req: &Request, wait: Duration) -> Result<Reply, String> {
    let id = conn.next_id;
    conn.next_id += 1;
    conn.pending = id;
    let mut line = serde_json::to_string(&RequestFrame { id, req: req.clone() })
        .map_err(|e| e.to_string())?;
    line.push('\n');
    let write = async {
        conn.writer.write_all(line.as_bytes()).await?;
        conn.writer.flush().await
    };
    tokio::time::timeout(wait, write)
        .await
        .map_err(|_| "Adinverse Studio tidak menerima permintaan".to_string())?
        .map_err(|e| e.to_string())?;
    next_reply_timeout(conn, wait).await
}

/// Next reply for the most recent request, waiting at most `DEFAULT_TIMEOUT`.
pub async fn next_reply(conn: &mut ControlConn) -> Result<Reply, String> {
    next_reply_timeout(conn, DEFAULT_TIMEOUT).await
}

pub async fn next_reply_timeout(conn: &mut ControlConn, wait: Duration) -> Result<Reply, String> {
    tokio::time::timeout(wait, read_reply(conn))
        .await
        .map_err(|_| "Adinverse Studio tidak menjawab".to_string())?
}

async fn read_reply(conn: &mut ControlConn) -> Result<Reply, String> {
    loop {
        let line = read_line_capped(&mut conn.reader, &mut conn.buf, MAX_LINE)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("koneksi ke Adinverse Studio terputus")?;
        if line.trim().is_empty() {
            continue;
        }
        let frame: ReplyFrame = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
        // id 0 = the server could not read the request id.
        if frame.id == conn.pending || frame.id == 0 {
            return Ok(frame.reply);
        }
    }
}
