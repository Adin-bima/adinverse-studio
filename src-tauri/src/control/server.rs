use super::proto::{Reply, ReplyFrame, RequestFrame};
use super::{MAX_LINE, read_line_capped, same_user, socket_name};
use interprocess::local_socket::{
    ListenerOptions,
    tokio::{Listener, Stream},
    traits::tokio::Listener as _,
};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use tokio::io::{AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinHandle;

/// Replies buffered per connection before `ReplySink::send` waits for the client to read.
pub const REPLY_QUEUE: usize = 64;
/// Requests one connection may have in flight; more get an `Error` reply.
pub const MAX_INFLIGHT_PER_CONN: usize = 16;
/// Requests in flight across all connections; more get an `Error` reply.
pub const MAX_INFLIGHT_TOTAL: usize = 256;
/// Open connections; further ones are closed right after accept.
pub const MAX_CONNECTIONS: usize = 64;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Handles one request. Each running handler holds an in-flight slot until its future ends,
/// so a handler that waits (a lease, a capacity wait) must also wait on `out.closed()`
/// (e.g. in `tokio::select!`) and return once it resolves: that is the client hanging up
/// or its connection failing.
pub trait ControlHandler: Send + Sync {
    fn handle(&self, req: super::Request, out: ReplySink) -> BoxFuture<'_, ()>;
}

/// Sends replies for one request. A request may get several replies (`Waiting` before
/// `Granted`); `closed` resolves once the client hangs up, which releases leases.
#[derive(Clone)]
pub struct ReplySink {
    id: u64,
    tx: mpsc::Sender<ReplyFrame>,
    closed: watch::Receiver<bool>,
}

impl ReplySink {
    /// Waits for room in the reply queue. False when the connection is gone.
    pub async fn send(&self, reply: Reply) -> bool {
        if self.is_closed() {
            return false;
        }
        let frame = ReplyFrame { id: self.id, reply };
        tokio::select! {
            r = self.tx.send(frame) => r.is_ok(),
            _ = self.closed() => false,
        }
    }

    pub fn is_closed(&self) -> bool {
        *self.closed.borrow() || self.tx.is_closed()
    }

    /// Resolves when the client closes the connection or the connection fails.
    pub async fn closed(&self) {
        let mut rx = self.closed.clone();
        tokio::select! {
            _ = rx.wait_for(|c| *c) => {}
            _ = self.tx.closed() => {}
        }
    }
}

impl ReplySink {
    /// A sink not backed by a socket (in-process waiters): replies land in the receiver,
    /// which must be drained; `true` on the sender acts as the client hanging up.
    pub fn detached(id: u64) -> (ReplySink, mpsc::Receiver<ReplyFrame>, watch::Sender<bool>) {
        let (tx, rx) = mpsc::channel(REPLY_QUEUE);
        let (closed_tx, closed) = watch::channel(false);
        (ReplySink { id, tx, closed }, rx, closed_tx)
    }
}

#[cfg(test)]
impl ReplySink {
    pub(crate) fn test_pair(id: u64) -> (ReplySink, mpsc::Receiver<ReplyFrame>, watch::Sender<bool>) {
        Self::detached(id)
    }
}

#[cfg(unix)]
fn remove_stale(name: &str) {
    let path = std::path::Path::new(name);
    if path.exists() && std::os::unix::net::UnixStream::connect(path).is_err() {
        let _ = std::fs::remove_file(path);
    }
}

fn bind(name: &str) -> io::Result<Listener> {
    #[cfg(unix)]
    {
        if let Some(dir) = std::path::Path::new(name).parent() {
            super::ensure_private_dir(dir)?;
        }
        remove_stale(name);
    }
    let opts = ListenerOptions::new().name(socket_name(name)?);
    #[cfg(target_os = "linux")]
    let opts = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt;
        opts.mode(0o600)
    };
    #[cfg(windows)]
    let opts = {
        use interprocess::os::windows::local_socket::ListenerOptionsExt;
        let sid = super::win::current_sid()
            .ok_or_else(|| io::Error::other("SID pengguna tidak terbaca"))?;
        opts.security_descriptor(super::win::owner_only_descriptor(&sid)?)
    };
    let listener = opts.create_tokio()?;
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(name, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(listener)
}

/// Binds `name` and serves connections on the current tokio runtime. A stale socket file
/// (no listener behind it) is removed first. Bind failure is logged and the task ends.
pub fn spawn_server(name: String, handler: Arc<dyn ControlHandler>) -> JoinHandle<()> {
    let listener = match bind(&name) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("control socket {name}: {e}");
            return tokio::spawn(async {});
        }
    };
    let total = Arc::new(Semaphore::new(MAX_INFLIGHT_TOTAL));
    let conns = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    tokio::spawn(async move {
        // Keep the listener (and on Unix its socket file) alive for the task's lifetime.
        loop {
            match listener.accept().await {
                Ok(stream) => {
                    if !same_user(&stream) {
                        continue;
                    }
                    let Ok(permit) = conns.clone().try_acquire_owned() else { continue };
                    let (h, t) = (handler.clone(), total.clone());
                    tokio::spawn(async move {
                        serve(stream, h, t).await;
                        drop(permit);
                    });
                }
                Err(e) => {
                    eprintln!("control socket accept: {e}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
        }
    })
}

async fn serve(stream: Stream, handler: Arc<dyn ControlHandler>, total: Arc<Semaphore>) {
    let (rd, wr) = tokio::io::split(stream);
    let (tx, rx) = mpsc::channel::<ReplyFrame>(REPLY_QUEUE);
    let (closed_tx, closed_rx) = watch::channel(false);
    // The writer ends once every sink is dropped or the peer stops accepting writes.
    tokio::spawn(write_loop(wr, rx));
    read_loop(rd, &tx, &closed_rx, &handler, &total).await;
    let _ = closed_tx.send(true);
}

async fn reply_error(tx: &mpsc::Sender<ReplyFrame>, id: u64, message: String) {
    let _ = tx.send(ReplyFrame { id, reply: Reply::Error { message } }).await;
}

async fn read_loop(
    rd: ReadHalf<Stream>,
    tx: &mpsc::Sender<ReplyFrame>,
    closed: &watch::Receiver<bool>,
    handler: &Arc<dyn ControlHandler>,
    total: &Arc<Semaphore>,
) {
    let mut reader = BufReader::new(rd);
    let mut buf = Vec::new();
    let local = Arc::new(Semaphore::new(MAX_INFLIGHT_PER_CONN));
    loop {
        let line = match read_line_capped(&mut reader, &mut buf, MAX_LINE).await {
            Ok(Some(l)) => l,
            Ok(None) => return,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                // The stream can no longer be framed: report and close.
                reply_error(tx, 0, e.to_string()).await;
                return;
            }
            Err(_) => return,
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let frame = match serde_json::from_str::<RequestFrame>(line) {
            Ok(f) => f,
            Err(e) => {
                let id = serde_json::from_str::<serde_json::Value>(line)
                    .ok()
                    .and_then(|v| v.get("id").and_then(serde_json::Value::as_u64))
                    .unwrap_or(0);
                reply_error(tx, id, e.to_string()).await;
                continue;
            }
        };
        // try_acquire, not acquire: waiting here would stop reading and so never see EOF.
        let Ok(conn_slot) = local.clone().try_acquire_owned() else {
            reply_error(tx, frame.id, "terlalu banyak permintaan berjalan di koneksi ini".into()).await;
            continue;
        };
        let Ok(total_slot) = total.clone().try_acquire_owned() else {
            reply_error(tx, frame.id, "Adinverse Studio sedang sibuk".into()).await;
            continue;
        };
        let sink = ReplySink { id: frame.id, tx: tx.clone(), closed: closed.clone() };
        let h = handler.clone();
        tokio::spawn(async move {
            h.handle(frame.req, sink).await;
            drop((conn_slot, total_slot));
        });
    }
}

async fn write_loop(mut wr: WriteHalf<Stream>, mut rx: mpsc::Receiver<ReplyFrame>) {
    while let Some(frame) = rx.recv().await {
        let Ok(mut line) = serde_json::to_string(&frame) else { continue };
        line.push('\n');
        if wr.write_all(line.as_bytes()).await.is_err() || wr.flush().await.is_err() {
            return;
        }
    }
}
