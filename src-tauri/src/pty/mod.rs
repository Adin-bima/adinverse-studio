use crate::herdr::error::HerdrError;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::mpsc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type OnData = Box<dyn Fn(Vec<u8>) + Send + Sync>;
type SharedOnData = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

const READ_BUF: usize = 64 * 1024;
/// Reads queued between the reader and the sender thread.
const OUT_QUEUE: usize = 64;
/// Upper bound of one merged `on_data` message (never exceeded).
const MAX_MERGE: usize = 512 * 1024;
/// How long the exit notifier waits for the reader to drain after the child
/// is gone (ConPTY may not deliver EOF until the master is dropped).
const DRAIN_GRACE: Duration = Duration::from_secs(2);

fn pty_err(e: impl std::fmt::Display) -> HerdrError {
    HerdrError::Io(std::io::Error::other(e.to_string()))
}

pub struct PtyHost {
    master: Mutex<Box<dyn MasterPty + Send>>,
    /// Feeds the writer thread; input never waits on a blocking write here.
    input: Mutex<mpsc::Sender<Vec<u8>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    on_data: Arc<Mutex<SharedOnData>>,
    exited: Arc<AtomicBool>,
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PtyHost>();
};

impl PtyHost {
    pub fn spawn(
        cmd: CommandBuilder,
        cols: u16,
        rows: u16,
        on_data: OnData,
        on_exit: Box<dyn Fn() + Send>,
    ) -> Result<PtyHost, HerdrError> {
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(pty_err)?;
        let mut child = pair.slave.spawn_command(cmd).map_err(pty_err)?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(pty_err)?;
        let mut writer = pair.master.take_writer().map_err(pty_err)?;
        let killer = child.clone_killer();

        let on_data: Arc<Mutex<SharedOnData>> = Arc::new(Mutex::new(Arc::from(on_data)));
        let exited = Arc::new(AtomicBool::new(false));
        let exited_w = exited.clone();
        let cb = on_data.clone();
        let (done_tx, done_rx) = mpsc::channel::<()>();

        // Reader -> sender: the first chunk goes out at once; while a delivery is still
        // running, later reads pile up in the channel and leave as one message. No timer.
        // Bounded: a slow consumer blocks the reader, so the kernel PTY buffer pushes back on the child.
        let (out_tx, out_rx) = mpsc::sync_channel::<Vec<u8>>(OUT_QUEUE);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; READ_BUF];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                    Ok(n) => {
                        if out_tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        std::thread::spawn(move || {
            let mut carry: Option<Vec<u8>> = None;
            loop {
                let mut data = match carry.take() {
                    Some(c) => c,
                    None => match out_rx.recv() {
                        Ok(d) => d,
                        Err(_) => break,
                    },
                };
                // A read that would push the message past MAX_MERGE starts the next one.
                while let Ok(more) = out_rx.try_recv() {
                    if data.len() + more.len() > MAX_MERGE {
                        carry = Some(more);
                        break;
                    }
                    data.extend(more);
                }
                let f = cb.lock().unwrap_or_else(|p| p.into_inner()).clone();
                f(data);
            }
            let _ = done_tx.send(());
        });

        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            while let Ok(mut data) = input_rx.recv() {
                // Coalesce whatever queued up meanwhile into one write.
                while let Ok(more) = input_rx.try_recv() {
                    data.extend(more);
                }
                if writer.write_all(&data).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });

        std::thread::spawn(move || {
            let _ = child.wait();
            exited_w.store(true, Ordering::SeqCst);
            let _ = done_rx.recv_timeout(DRAIN_GRACE);
            on_exit();
        });

        Ok(PtyHost {
            master: Mutex::new(pair.master),
            input: Mutex::new(input_tx),
            killer: Mutex::new(killer),
            on_data,
            exited,
        })
    }

    fn ensure_alive(&self) -> Result<(), HerdrError> {
        if self.exited.load(Ordering::SeqCst) {
            return Err(HerdrError::Io(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "pty child has exited",
            )));
        }
        Ok(())
    }

    /// Queues `data` for the writer thread, in call order. Does not block.
    pub fn write(&self, data: &[u8]) -> Result<(), HerdrError> {
        self.ensure_alive()?;
        self.input
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send(data.to_vec())
            .map_err(|_| {
                HerdrError::Io(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "pty writer closed"))
            })
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), HerdrError> {
        self.ensure_alive()?;
        self.master
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(pty_err)
    }

    /// Idempotent; errors (already exited) are ignored.
    pub fn kill(&self) {
        let _ = self.killer.lock().unwrap_or_else(|p| p.into_inner()).kill();
    }

    pub fn set_on_data(&self, on_data: OnData) {
        *self.on_data.lock().unwrap_or_else(|p| p.into_inner()) = Arc::from(on_data);
    }
}

impl Drop for PtyHost {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    fn sh(script: &str) -> CommandBuilder {
        let mut c = CommandBuilder::new("sh");
        c.arg("-c");
        c.arg(script);
        c
    }

    fn wait_until(mut f: impl FnMut() -> bool, secs: u64) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        f()
    }

    #[test]
    fn echoes_and_exits() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let exited = Arc::new(AtomicUsize::new(0));
        let (b, e) = (buf.clone(), exited.clone());
        let host = PtyHost::spawn(
            sh("printf hi; read x; printf \"<$x>\""),
            80,
            24,
            Box::new(move |d| b.lock().unwrap().extend(d)),
            Box::new(move || {
                e.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        let has = |s: &str| String::from_utf8_lossy(&buf.lock().unwrap()).contains(s);
        assert!(wait_until(|| has("hi"), 5));
        host.write(b"ok\n").unwrap();
        assert!(wait_until(|| has("<ok>"), 5));
        assert!(wait_until(|| exited.load(Ordering::SeqCst) == 1, 5));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(exited.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn queued_writes_keep_order() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let b = buf.clone();
        let host = PtyHost::spawn(
            sh("stty -echo; printf ready; head -c 1890"),
            80,
            24,
            Box::new(move |d| b.lock().unwrap().extend(d)),
            Box::new(|| {}),
        )
        .unwrap();
        let text = || String::from_utf8_lossy(&buf.lock().unwrap()).into_owned();
        assert!(wait_until(|| text().contains("ready"), 5));
        let expected: String = (0..270).map(|i| format!("{i:06}")).collect::<Vec<_>>().join("\n");
        for i in 0..270 {
            host.write(format!("{i:06}\n").as_bytes()).unwrap();
        }
        assert!(wait_until(|| text().replace('\r', "").contains(&expected), 5), "got {}", text());
    }

    #[test]
    fn slow_consumer_gets_merged_output_in_order() {
        let ys = Arc::new(AtomicUsize::new(0));
        let max = Arc::new(AtomicUsize::new(0));
        let (y, m) = (ys.clone(), max.clone());
        let _host = PtyHost::spawn(
            sh("yes | head -c 1000000"),
            80,
            24,
            Box::new(move |d| {
                y.fetch_add(d.iter().filter(|b| **b == b'y').count(), Ordering::SeqCst);
                m.fetch_max(d.len(), Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(30));
            }),
            Box::new(|| {}),
        )
        .unwrap();
        assert!(wait_until(|| ys.load(Ordering::SeqCst) == 500_000, 20));
        let m = max.load(Ordering::SeqCst);
        assert!(m > 8 * 1024 && m <= MAX_MERGE, "reads were not merged or exceeded the cap: {m}");
    }

    #[test]
    fn stalled_consumer_blocks_the_reader() {
        let release = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicUsize::new(0));
        let (r, e) = (release.clone(), exited.clone());
        let _host = PtyHost::spawn(
            sh("yes | head -c 60000000"),
            80,
            24,
            Box::new(move |_| {
                while !r.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }),
            Box::new(move || {
                e.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        // Unbounded queueing would let the child finish 60 MB at once; backpressure keeps it blocked.
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(exited.load(Ordering::SeqCst), 0, "child ran ahead of a stalled consumer");
        release.store(true, Ordering::SeqCst);
        assert!(wait_until(|| exited.load(Ordering::SeqCst) == 1, 30));
    }

    #[test]
    fn resize_reaches_child() {
        let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let b = buf.clone();
        let host = PtyHost::spawn(
            sh("sleep 0.2; stty size"),
            80,
            24,
            Box::new(move |d| b.lock().unwrap().extend(d)),
            Box::new(|| {}),
        )
        .unwrap();
        host.resize(100, 30).unwrap();
        assert!(wait_until(
            || String::from_utf8_lossy(&buf.lock().unwrap()).contains("30 100"),
            5
        ));
    }

    #[test]
    fn heavy_output_does_not_block_writer() {
        let total = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let tail = Arc::new(Mutex::new(Vec::<u8>::new()));
        let (t, d, tl) = (total.clone(), done.clone(), tail.clone());
        let host = PtyHost::spawn(
            sh("yes | head -c 20000000; read x; echo done"),
            80,
            24,
            Box::new(move |data| {
                t.fetch_add(data.len(), Ordering::SeqCst);
                let mut tl = tl.lock().unwrap();
                tl.extend_from_slice(&data[data.len().saturating_sub(64)..]);
                let n = tl.len();
                if n > 64 {
                    tl.drain(..n - 64);
                }
                if String::from_utf8_lossy(&tl).contains("done") {
                    d.store(true, Ordering::SeqCst);
                }
            }),
            Box::new(|| {}),
        )
        .unwrap();
        let start = Instant::now();
        host.write(b"\n").unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(wait_until(|| done.load(Ordering::SeqCst), 30));
        assert!(total.load(Ordering::SeqCst) >= 20_000_000);
    }

    #[test]
    fn set_on_data_swaps_destination() {
        let a = Arc::new(Mutex::new(Vec::<u8>::new()));
        let b = Arc::new(Mutex::new(Vec::<u8>::new()));
        let a2 = a.clone();
        let host = PtyHost::spawn(
            sh("printf one; read x; printf two"),
            80,
            24,
            Box::new(move |d| a2.lock().unwrap().extend(d)),
            Box::new(|| {}),
        )
        .unwrap();
        assert!(wait_until(
            || String::from_utf8_lossy(&a.lock().unwrap()).contains("one"),
            5
        ));
        let b2 = b.clone();
        host.set_on_data(Box::new(move |d| b2.lock().unwrap().extend(d)));
        host.write(b"\n").unwrap();
        assert!(wait_until(
            || String::from_utf8_lossy(&b.lock().unwrap()).contains("two"),
            5
        ));
    }

    #[test]
    fn kill_is_idempotent_and_fires_exit_once() {
        let exited = Arc::new(AtomicUsize::new(0));
        let e = exited.clone();
        let host = PtyHost::spawn(
            sh("sleep 30"),
            80,
            24,
            Box::new(|_| {}),
            Box::new(move || {
                e.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        host.kill();
        host.kill();
        assert!(wait_until(|| exited.load(Ordering::SeqCst) == 1, 5));
        host.kill();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(exited.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn callback_may_call_set_on_data_without_deadlock() {
        let host_slot: Arc<Mutex<Option<Arc<PtyHost>>>> = Arc::new(Mutex::new(None));
        let new_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        let swapped = Arc::new(AtomicBool::new(false));
        let (slot, nb, sw) = (host_slot.clone(), new_buf.clone(), swapped.clone());
        let host = Arc::new(
            PtyHost::spawn(
                sh("sleep 0.3; printf one; read x; printf two"),
                80,
                24,
                Box::new(move |_| {
                    let nb = nb.clone();
                    if let Some(h) = slot.lock().unwrap().as_ref() {
                        if !sw.swap(true, Ordering::SeqCst) {
                            h.set_on_data(Box::new(move |d| nb.lock().unwrap().extend(d)));
                        }
                    }
                }),
                Box::new(|| {}),
            )
            .unwrap(),
        );
        *host_slot.lock().unwrap() = Some(host.clone());
        assert!(wait_until(|| swapped.load(Ordering::SeqCst), 5));
        host.write(b"\n").unwrap();
        assert!(wait_until(
            || String::from_utf8_lossy(&new_buf.lock().unwrap()).contains("two"),
            5
        ));
        *host_slot.lock().unwrap() = None;
    }

    #[test]
    fn swap_while_output_flows_loses_nothing() {
        let total = Arc::new(AtomicUsize::new(0));
        let t1 = total.clone();
        let host = PtyHost::spawn(
            sh("yes | head -c 5000000"),
            80,
            24,
            Box::new(move |d| {
                t1.fetch_add(d.len(), Ordering::SeqCst);
            }),
            Box::new(|| {}),
        )
        .unwrap();
        for _ in 0..50 {
            let t = total.clone();
            host.set_on_data(Box::new(move |d| {
                t.fetch_add(d.len(), Ordering::SeqCst);
            }));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(wait_until(|| total.load(Ordering::SeqCst) >= 5_000_000, 30));
    }

    #[test]
    fn tail_output_delivered_before_on_exit() {
        let total = Arc::new(AtomicUsize::new(0));
        let at_exit = Arc::new(AtomicUsize::new(usize::MAX));
        let (t, t2, ae) = (total.clone(), total.clone(), at_exit.clone());
        let _host = PtyHost::spawn(
            sh("yes | head -c 3000000"),
            80,
            24,
            Box::new(move |d| {
                t.fetch_add(d.len(), Ordering::SeqCst);
            }),
            Box::new(move || ae.store(t2.load(Ordering::SeqCst), Ordering::SeqCst)),
        )
        .unwrap();
        assert!(wait_until(|| at_exit.load(Ordering::SeqCst) != usize::MAX, 30));
        assert!(at_exit.load(Ordering::SeqCst) >= 3_000_000);
    }

    #[test]
    fn write_and_resize_after_exit_error() {
        let exited = Arc::new(AtomicBool::new(false));
        let e = exited.clone();
        let host = PtyHost::spawn(
            sh("true"),
            80,
            24,
            Box::new(|_| {}),
            Box::new(move || e.store(true, Ordering::SeqCst)),
        )
        .unwrap();
        assert!(wait_until(|| exited.load(Ordering::SeqCst), 5));
        assert!(host.write(b"x").is_err());
        assert!(host.resize(10, 10).is_err());
    }
}
