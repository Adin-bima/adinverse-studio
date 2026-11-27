//! Local control channel between the GUI (server) and the CLI (client): newline-delimited
//! JSON frames over a Unix socket (file mode 0600) or a per-user Windows named pipe.

pub mod client;
pub mod handler;
pub mod proto;
pub mod server;
#[cfg(windows)]
mod win;

pub use client::{ControlConn, connect, next_reply, next_reply_timeout, request, request_timeout};
pub use proto::{Reply, ReplyFrame, Request, RequestFrame};
pub use server::{BoxFuture, ControlHandler, ReplySink, spawn_server};

use interprocess::local_socket::Name;
use std::io;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};
use std::path::{Path, PathBuf};

/// Same directory as Tauri's `app_data_dir()` for this app identifier.
pub const APP_IDENTIFIER: &str = "dev.adin.adinverse-studio";

/// Identifier of the previous app name; its data folder is migrated on first start.
pub const LEGACY_IDENTIFIER: &str = "dev.adin.herdr-shell";

/// App data directory resolved without Tauri, for the CLI.
pub fn cli_data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(APP_IDENTIFIER))
}

/// Longest accepted frame line (bytes, without the newline).
pub const MAX_LINE: usize = 64 * 1024;

/// Creates `dir` (and missing parents) readable by the current user only on Unix.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Scope for the Windows pipe name: the current user's SID on Windows (a name another
/// user cannot predict and claim first), the sanitised login name elsewhere.
pub fn current_user() -> String {
    #[cfg(windows)]
    if let Some(sid) = win::current_sid() {
        return sid;
    }
    let raw = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let clean: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    if clean.is_empty() { "user".into() } else { clean }
}

/// Unix: `<data_dir>/control.sock`. Windows: `adinverse-studio-<user>` (namespaced pipe).
pub fn control_name(data_dir: &Path, user: &str) -> String {
    #[cfg(windows)]
    {
        let _ = data_dir;
        format!("adinverse-studio-{user}")
    }
    #[cfg(not(windows))]
    {
        let _ = user;
        data_dir.join("control.sock").to_string_lossy().into_owned()
    }
}

/// Control endpoint of the previous app: `<legacy_data_dir>/control.sock` on Unix,
/// the `herdr-shell-<user>` pipe on Windows. `None` when no data dir resolves.
pub fn legacy_control_name(user: &str) -> Option<String> {
    #[cfg(windows)]
    {
        Some(format!("herdr-shell-{user}"))
    }
    #[cfg(not(windows))]
    {
        let _ = user;
        crate::migrate::legacy_data_dir().map(|d| d.join("control.sock").to_string_lossy().into_owned())
    }
}

pub(crate) fn socket_name(name: &str) -> io::Result<Name<'_>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        name.to_ns_name::<GenericNamespaced>()
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        name.to_fs_name::<GenericFilePath>()
    }
}

/// True when the peer runs as the same user: Unix compares effective uids, Windows compares
/// the token user SID of the peer process (server pid on the client side, client pid on
/// the server side) with ours.
pub(crate) fn same_user<S: interprocess::local_socket::traits::StreamCommon>(stream: &S) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: geteuid has no preconditions and cannot fail.
        let me = unsafe { libc::geteuid() };
        matches!(stream.peer_creds().map(|c| c.euid()), Ok(Some(uid)) if uid == me)
    }
    #[cfg(windows)]
    {
        let Some(pid) = stream.peer_creds().ok().and_then(|c| c.pid()) else { return false };
        match (win::process_sid(pid), win::current_sid()) {
            (Some(peer), Some(me)) => peer == me,
            _ => false,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = stream;
        false
    }
}

/// Marker inside the `InvalidData` error of an over-long line (vs. invalid UTF-8).
#[derive(Debug)]
pub(crate) struct LineTooLong(pub usize);

impl std::fmt::Display for LineTooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "baris melebihi {} byte", self.0)
    }
}

impl std::error::Error for LineTooLong {}

/// Reads one `\n`-terminated line of at most `max` bytes. `Ok(None)` at end of stream
/// (a trailing partial line is dropped); an over-long line is `InvalidData`. Cancel-safe:
/// bytes already taken from the reader stay in `buf` for the next call.
pub(crate) async fn read_line_capped<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> io::Result<Option<String>> {
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() {
            buf.clear();
            return Ok(None);
        }
        let (take, done) = match chunk.iter().position(|b| *b == b'\n') {
            Some(i) => (i + 1, true),
            None => (chunk.len(), false),
        };
        let body = if done { take - 1 } else { take };
        if buf.len() + body > max {
            buf.clear();
            return Err(io::Error::new(io::ErrorKind::InvalidData, LineTooLong(max)));
        }
        buf.extend_from_slice(&chunk[..body]);
        reader.consume(take);
        if done {
            let line = std::mem::take(buf);
            return String::from_utf8(line)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
        }
    }
}

#[cfg(test)]
mod tests;
