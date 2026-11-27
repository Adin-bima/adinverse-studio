//! Leases in `GateService`: slots and account sets held by a pane until released, until the
//! pane is gone, or until `LEASE_TTL_MS` passes without use.
//!
//! A slot lease is a `SlotGuard` plus the slot lock file, held by this GUI process: a GUI
//! restart frees both. Expiry is checked on every memory sample (`spawn_watch`), no timer.

use super::accounts::{Pick, load_pools, pick};
use super::lease::{IdKind, LeaseBook, LeaseHolder, LeaseInfo, LeaseKind};
use super::service::lock;
use super::{GateName, GateService, Need, Outcome, SlotGuard, slots};
use crate::control::{Reply, ReplySink};
use crate::queue::scheduler::PaneSource;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// Sent on every change of the lease book; payload `{ "leases": [LeaseInfo] }`.
pub const EV_LEASES: &str = "leases-changed";
/// Longest wait for a lease.
pub const MAX_LEASE_WAIT_S: u64 = 600;

/// What a lease holds until it leaves the book.
pub(super) enum LeaseRes {
    Slot { guard: SlotGuard, file: std::fs::File },
    Accounts,
}

/// Clients never end or extend an `assistant:*` slot: Adinverse Studio holds those.
fn refuse_assistant(book: &LeaseBook<LeaseRes>, id: &str) -> Result<(), String> {
    match book.get(id) {
        Some(info) if info.is_assistant_slot() => Err(format!("lease {id} milik gerbang asisten, diatur Adinverse Studio")),
        _ => Ok(()),
    }
}

impl GateService {
    /// Frees what left the book. Call without the lease lock held: the slot file is
    /// unlocked before the guard re-evaluates the waiters, so the next one can take it.
    fn free(&self, res: LeaseRes) {
        match res {
            LeaseRes::Slot { guard, file } => {
                drop(file);
                drop(guard);
            }
            LeaseRes::Accounts => self.accounts_changed.notify_waiters(),
        }
    }

    fn emit_leases(&self) {
        self.emitter.emit(EV_LEASES, json!({ "leases": self.list_leases() }));
        self.emit_usage();
    }

    fn free_all(&self, gone: Vec<(LeaseInfo, LeaseRes)>) -> usize {
        let n = gone.len();
        for (_, res) in gone {
            self.free(res);
        }
        if n > 0 {
            self.emit_leases();
        }
        n
    }

    fn deadline(timeout_s: u64) -> Instant {
        Instant::now() + Duration::from_secs(timeout_s.min(MAX_LEASE_WAIT_S))
    }

    /// Waits for a slot of `gate` (at most `timeout_s`, clamped to 600) and keeps it,
    /// with its lock file, for `holder` until released or expired.
    pub async fn lease_slot(
        self: &Arc<Self>,
        gate: GateName,
        expect_mb: Option<u64>,
        holder: LeaseHolder,
        timeout_s: u64,
        out: &ReplySink,
    ) -> Result<LeaseInfo, String> {
        self.touch(&holder);
        let label = format!("lease {gate} · {holder}");
        let need = Need::Slot { gate: gate.clone(), expect_mb };
        let guard = match self.wait_as(need, label, Some(holder.clone()), out, Some(Self::deadline(timeout_s))).await {
            Outcome::Granted(g) => g,
            Outcome::TimedOut(reason) | Outcome::Denied(reason) => return Err(reason),
            Outcome::Closed => return Err("koneksi ditutup".into()),
        };
        let n = guard.slot.unwrap_or(1);
        let file = match slots::lock_granted(&self.data_dir, &gate, n).await {
            Ok(Some(f)) => f,
            Ok(None) => return Err(format!("slot {n} dipakai proses lain")),
            Err(e) => return Err(format!("gagal mengunci slot {gate}: {e}")),
        };
        let info = lock(&self.leases).insert(
            holder.clone(),
            LeaseKind::Slot { gate: gate.clone(), slot: n },
            self.now_ms(),
            LeaseRes::Slot { guard, file },
        );
        let cmd = format!("lease {} {holder}", info.id);
        if let Err(e) = slots::write_holder(&self.data_dir, &gate, n, std::process::id(), &cmd, Some(&holder.session), Some(&holder.pane)) {
            // Only the holder display is lost.
            eprintln!("{}: {e}", slots::holder_path(&self.data_dir, &gate, n).display());
        }
        self.emit_leases();
        Ok(info)
    }

    /// Picks one free account of every pool in `pools` for `holder`, all or nothing,
    /// waiting (at most `timeout_s`, clamped to 600) while a pool is used up.
    pub async fn lease_accounts(
        self: &Arc<Self>,
        pools: Vec<String>,
        holder: LeaseHolder,
        timeout_s: u64,
        out: &ReplySink,
    ) -> Result<LeaseInfo, String> {
        self.touch(&holder);
        let deadline = Self::deadline(timeout_s);
        let mut tick = tokio::time::interval(super::service::WAITING_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            // Registered before the pick, so a release in between is not missed.
            let changed = self.accounts_changed.notified();
            tokio::pin!(changed);
            let all = load_pools(&self.data_dir)?;
            self.set_pool_sizes(&all);
            let reason = {
                let mut book = lock(&self.leases);
                // Checked under the same lock as the pick: a second wait of this pane must
                // not take another account of a pool it got meanwhile.
                if let Some((pool, (account, id))) = pools.iter().find_map(|p| book.account_of(&holder, p).map(|a| (p, a))) {
                    return Err(format!("pane ini sudah memegang akun {pool} ({account}, lease {id})"));
                }
                match pick(&all, &pools, &book.held_accounts())? {
                    Pick::Got(accounts) => {
                        let info = book.insert(holder, LeaseKind::Accounts { accounts }, self.now_ms(), LeaseRes::Accounts);
                        drop(book);
                        self.emit_leases();
                        return Ok(info);
                    }
                    Pick::Wait(reason) => reason,
                }
            };
            loop {
                tokio::select! {
                    biased;
                    _ = &mut changed => break,
                    _ = out.closed() => return Err("koneksi ditutup".into()),
                    _ = tokio::time::sleep_until(deadline) => return Err(reason),
                    _ = tick.tick() => {
                        out.send(Reply::Waiting { reason: reason.clone(), awaiting_user: false }).await;
                    }
                }
            }
        }
    }

    /// Ends lease `id` of `holder`.
    pub fn release_lease(self: &Arc<Self>, id: &str, holder: &LeaseHolder) -> Result<(), String> {
        let (_, res) = lock(&self.leases).release(id, holder)?;
        self.free(res);
        self.emit_leases();
        Ok(())
    }

    /// `release_lease` for a client (control socket, MCP, CLI) that releases one kind only
    /// (`release_slot`, `release_account`): an id of the other kind is refused, and so is an
    /// `assistant:*` slot.
    pub fn release_lease_of(self: &Arc<Self>, kind: IdKind, id: &str, holder: &LeaseHolder) -> Result<(), String> {
        if LeaseKind::of_id(id) != Some(kind) {
            return Err(match kind {
                IdKind::Slot => format!("bukan lease slot: {id}"),
                IdKind::Accounts => format!("bukan lease akun: {id}"),
            });
        }
        let (_, res) = {
            let mut book = lock(&self.leases);
            refuse_assistant(&book, id)?;
            book.release(id, holder)?
        };
        self.free(res);
        self.emit_leases();
        Ok(())
    }

    /// Moves lease `id` from `from` to `to` (in-app API: allowed for `assistant:*` slots)
    /// and rewrites the slot holder file for the new holder's session.
    pub fn reassign_lease(self: &Arc<Self>, id: &str, from: &LeaseHolder, to: LeaseHolder) -> Result<LeaseInfo, String> {
        let info = lock(&self.leases).reassign(id, from, to.clone(), self.now_ms())?;
        if let LeaseKind::Slot { gate, slot } = &info.kind {
            let cmd = format!("lease {} {to}", info.id);
            if let Err(e) = slots::write_holder(&self.data_dir, gate, *slot, std::process::id(), &cmd, Some(&to.session), Some(&to.pane)) {
                // Only the holder display is stale.
                eprintln!("{}: {e}", slots::holder_path(&self.data_dir, gate, *slot).display());
            }
        }
        self.emit_leases();
        Ok(info)
    }

    pub fn holder_leases(&self, holder: &LeaseHolder) -> Vec<LeaseInfo> {
        lock(&self.leases).list().into_iter().filter(|l| l.holder == *holder).collect()
    }

    /// Extends lease `id` and every other lease of `holder` by `LEASE_TTL_MS` from now.
    /// A client path: an `assistant:*` slot is refused.
    pub fn renew_lease(self: &Arc<Self>, id: &str, holder: &LeaseHolder) -> Result<LeaseInfo, String> {
        let info = {
            let mut book = lock(&self.leases);
            refuse_assistant(&book, id)?;
            let now = self.now_ms();
            let info = book.renew(id, holder, now)?;
            book.touch(holder, now);
            info
        };
        self.emit_leases();
        Ok(info)
    }

    /// Ends every lease of `holder`; `assistant:*` slots only with `include_assistant`.
    pub fn release_holder(self: &Arc<Self>, holder: &LeaseHolder, include_assistant: bool) -> usize {
        let gone = lock(&self.leases).release_holder(holder, include_assistant);
        self.free_all(gone)
    }

    /// The holder is active: its leases live another `LEASE_TTL_MS` from now.
    pub fn touch(&self, holder: &LeaseHolder) {
        let n = lock(&self.leases).touch(holder, self.now_ms());
        if n > 0 {
            self.emit_leases();
        }
    }

    pub fn list_leases(&self) -> Vec<LeaseInfo> {
        lock(&self.leases).list()
    }

    pub fn set_pane_source(&self, p: Arc<dyn PaneSource>) {
        *lock(&self.pane_source) = Some(p);
    }

    /// Ends leases whose pane is no longer in its session's view (after a grace period for
    /// new leases). Sessions the source does not know are left to the TTL.
    pub fn reap_gone_panes(self: &Arc<Self>) {
        let Some(source) = lock(&self.pane_source).clone() else { return };
        let sessions = lock(&self.leases).sessions();
        for session in sessions {
            let Some(panes) = source.panes(&session) else { continue };
            let ids: Vec<String> = panes.into_iter().map(|(id, _)| id).collect();
            let gone = lock(&self.leases).release_gone(&session, &ids, self.now_ms());
            self.free_all(gone);
        }
    }

    /// Ends leases unused for `LEASE_TTL_MS`.
    pub fn expire_leases(self: &Arc<Self>) {
        let gone = lock(&self.leases).expire(self.now_ms());
        self.free_all(gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Emitter;
    use crate::control::{Reply, ReplySink};
    use crate::gate::lease::{LeaseHolder, LeaseKind};
    use crate::gate::{GateName, GateService, slots};
    use crate::memory::{Limits, Sample};
    use crate::model::AgentStatus;
    use crate::queue::scheduler::PaneSource;
    use serde_json::Value;
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::watch;
    use tokio::time::Instant;

    #[derive(Default)]
    struct VecEmitter(Mutex<Vec<(String, Value)>>);
    impl Emitter for VecEmitter {
        fn emit(&self, event: &str, payload: Value) {
            self.0.lock().unwrap().push((event.into(), payload));
        }
    }

    thread_local! {
        /// Tokio time at the start of this test (each test runs on its own thread).
        static BASE: Cell<Option<Instant>> = const { Cell::new(None) };
    }

    /// Milliseconds that follow tokio's paused time.
    fn tokio_clock() -> u64 {
        let now = Instant::now();
        let base = BASE.with(|b| {
            let base = b.get().unwrap_or(now);
            b.set(Some(base));
            base
        });
        1_000 + u64::try_from((now - base).as_millis()).unwrap_or(u64::MAX)
    }

    fn sample() -> Sample {
        Sample { at_ms: 1, avail_mb: 20000, total_mb: 32768, swap_free_mb: 0, ..Sample::default() }
    }

    struct Fx {
        svc: Arc<GateService>,
        tx: watch::Sender<Sample>,
        em: Arc<VecEmitter>,
        dir: tempfile::TempDir,
    }

    fn fx(limits: Limits) -> Fx {
        tokio_clock();
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = watch::channel(sample());
        let em = Arc::new(VecEmitter::default());
        let svc = GateService::with_clock(rx, em.clone(), dir.path().to_path_buf(), limits, tokio_clock);
        Fx { svc, tx, em, dir }
    }

    fn h(pane: &str) -> LeaseHolder {
        LeaseHolder { session: "kerja".into(), pane: pane.into() }
    }

    fn browser_usage(svc: &GateService) -> (u8, u8) {
        let u = svc.usage().into_iter().find(|u| u.gate == GateName::browser()).unwrap();
        (u.in_use, u.slots)
    }

    fn ids(svc: &GateService) -> Vec<String> {
        svc.list_leases().into_iter().map(|l| l.id).collect()
    }

    fn write_pools(f: &Fx, json: &str) {
        std::fs::write(f.dir.path().join(crate::gate::accounts::POOLS_FILE), json).unwrap();
    }

    fn pools(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn lease_holds_slot_file_until_released() {
        let f = fx(Limits::default());
        let (out, _r, _c) = ReplySink::test_pair(1);
        let info = f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        assert_eq!(info.id, "s1");
        assert_eq!(info.kind, LeaseKind::Slot { gate: GateName::browser(), slot: 1 });
        assert!(slots::is_held(f.dir.path(), &GateName::browser(), 1));
        let holder = slots::read_holder(f.dir.path(), &GateName::browser(), 1).unwrap();
        assert_eq!(holder.pid, std::process::id());
        assert_eq!(holder.cmd, "lease s1 kerja/A");
        assert_eq!(holder.session.as_deref(), Some("kerja"));
        assert_eq!(browser_usage(&f.svc), (1, 4));
        f.svc.release_lease("s1", &h("A")).unwrap();
        assert!(!slots::is_held(f.dir.path(), &GateName::browser(), 1));
        assert_eq!(browser_usage(&f.svc), (0, 4));
        assert!(f.svc.list_leases().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn lease_expires_after_ttl_and_next_waiter_gets_slot() {
        let one = Limits { browser_slots: 1, ..Limits::default() };
        let f = fx(one.clone());
        // The watcher reads `limits.json`: save the limit there too.
        f.svc.set_limits(one).unwrap();
        let watch = f.svc.spawn_watch();
        let (oa, _ra, _ca) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &oa).await.unwrap();
        // B asks later, so its own 600 s limit lies beyond A's expiry.
        tokio::time::sleep(Duration::from_secs(400)).await;
        let (ob, _rb, _cb) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let b = tokio::spawn(async move { svc.lease_slot(GateName::browser(), None, h("B"), 600, &ob).await });
        settle().await;
        assert!(!b.is_finished());
        tokio::time::sleep(Duration::from_secs(499)).await;
        f.tx.send(sample()).unwrap();
        settle().await;
        assert!(!b.is_finished(), "899 s: A still holds");
        assert_eq!(ids(&f.svc), ["s1"]);
        tokio::time::sleep(Duration::from_secs(1)).await;
        f.tx.send(sample()).unwrap();
        let got = b.await.unwrap().unwrap();
        assert_eq!(got.kind, LeaseKind::Slot { gate: GateName::browser(), slot: 1 });
        assert_eq!(got.holder, h("B"));
        assert_eq!(ids(&f.svc), ["s2"]);
        watch.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn heavy_use_renews_leases() {
        let f = fx(Limits::default());
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        tokio::time::sleep(Duration::from_secs(600)).await;
        f.svc.touch(&h("A"));
        tokio::time::sleep(Duration::from_secs(300)).await;
        f.svc.expire_leases();
        assert_eq!(ids(&f.svc), ["s1"]);
        tokio::time::sleep(Duration::from_secs(600)).await;
        f.svc.expire_leases();
        assert!(f.svc.list_leases().is_empty());
        assert!(!slots::is_held(f.dir.path(), &GateName::browser(), 1));
    }

    #[tokio::test(start_paused = true)]
    async fn renew_unknown_lease_is_error() {
        let f = fx(Limits::default());
        let (out, _r, _c) = ReplySink::test_pair(1);
        let first = f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        assert_eq!(f.svc.renew_lease("s3", &h("A")).unwrap_err(), "lease s3 tidak dikenal");
        assert_eq!(f.svc.renew_lease("s1", &h("B")).unwrap_err(), "lease s1 milik pane lain");
        tokio::time::sleep(Duration::from_secs(60)).await;
        let renewed = f.svc.renew_lease("s1", &h("A")).unwrap();
        assert_eq!(renewed.expires_ms, first.expires_ms + 60_000);
    }

    #[tokio::test(start_paused = true)]
    async fn lease_times_out_with_reason() {
        let f = fx(Limits { browser_slots: 1, ..Limits::default() });
        let (oa, _ra, _ca) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &oa).await.unwrap();
        let (ob, _rb, _cb) = ReplySink::test_pair(2);
        let t0 = Instant::now();
        let err = f.svc.lease_slot(GateName::browser(), None, h("B"), 5, &ob).await.unwrap_err();
        assert!(err.starts_with("slot browser penuh (1/1)"), "{err}");
        assert_eq!((Instant::now() - t0).as_secs(), 5);
        assert_eq!(ids(&f.svc), ["s1"]);
    }

    #[tokio::test(start_paused = true)]
    async fn last_account_goes_to_one_waiter_then_the_next() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"version":1,"pools":{"admin":["ADMIN1"]}}"#);
        let mut tasks = Vec::new();
        let mut rxs = Vec::new();
        for (i, pane) in ["A", "B"].into_iter().enumerate() {
            let (out, rx, c) = ReplySink::test_pair(i as u64);
            rxs.push((rx, c));
            let svc = f.svc.clone();
            tasks.push(tokio::spawn(async move { svc.lease_accounts(pools(&["admin"]), h(pane), 600, &out).await }));
        }
        settle().await;
        let done: Vec<usize> = (0..2).filter(|i| tasks[*i].is_finished()).collect();
        assert_eq!(done.len(), 1, "exactly one gets the last account");
        let (won, lost) = (done[0], 1 - done[0]);
        let lost_task = tasks.remove(lost);
        let won_task = tasks.remove(0);
        let first = won_task.await.unwrap().unwrap();
        let admin1: BTreeMap<String, String> = [("admin".to_string(), "ADMIN1".to_string())].into();
        assert_eq!(first.kind, LeaseKind::Accounts { accounts: admin1.clone() });
        let rx = &mut rxs[lost].0;
        assert_eq!(
            rx.recv().await.unwrap().reply,
            Reply::Waiting { reason: "pool admin habis (1/1 dipakai)".into(), awaiting_user: false }
        );
        assert!(!lost_task.is_finished());
        let owner = if won == 0 { h("A") } else { h("B") };
        f.svc.release_lease(&first.id, &owner).unwrap();
        let second = lost_task.await.unwrap().unwrap();
        assert_eq!(second.kind, LeaseKind::Accounts { accounts: admin1 });
        assert_ne!(second.holder, owner);
        assert_eq!(f.svc.list_leases().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn one_account_per_pool_per_pane() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"pools":{"admin":["ADMIN1","ADMIN2"],"bo":["BO1"]}}"#);
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_accounts(pools(&["admin"]), h("A"), 5, &out).await.unwrap();
        let err = f.svc.lease_accounts(pools(&["admin", "bo"]), h("A"), 5, &out).await.unwrap_err();
        assert!(err.starts_with("pane ini sudah memegang akun admin"), "{err}");
        assert_eq!(err, "pane ini sudah memegang akun admin (ADMIN1, lease a1)");
        // Another pane still gets one.
        f.svc.lease_accounts(pools(&["admin", "bo"]), h("B"), 5, &out).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn same_pane_waiting_twice_gets_one_account_per_pool() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"pools":{"admin":["ADMIN1","ADMIN2"]}}"#);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let b = f.svc.lease_accounts(pools(&["admin"]), h("B"), 5, &out).await.unwrap();
        let c = f.svc.lease_accounts(pools(&["admin"]), h("C"), 5, &out).await.unwrap();
        let mut waiters = Vec::new();
        for i in 0..2 {
            let (o, rx, cl) = ReplySink::test_pair(10 + i);
            let svc = f.svc.clone();
            waiters.push((tokio::spawn(async move { svc.lease_accounts(pools(&["admin"]), h("A"), 600, &o).await }), rx, cl));
        }
        settle().await;
        f.svc.release_lease(&b.id, &h("B")).unwrap();
        settle().await;
        f.svc.release_lease(&c.id, &h("C")).unwrap();
        settle().await;
        let mut results = Vec::new();
        for (t, _rx, _cl) in waiters {
            results.push(tokio::time::timeout(Duration::from_secs(1), t).await.expect("waiter still waiting").unwrap());
        }
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
        let err = results.iter().find_map(|r| r.as_ref().err()).unwrap();
        assert!(err.starts_with("pane ini sudah memegang akun admin"), "{err}");
        let a_leases: Vec<_> = f.svc.list_leases().into_iter().filter(|l| l.holder == h("A")).collect();
        assert_eq!(a_leases.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn client_paths_refuse_assistant_slot() {
        let f = fx(Limits::default());
        let fe = GateName::parse("assistant:fe").unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let a = f.svc.lease_slot(fe.clone(), None, h("A"), 120, &out).await.unwrap();
        let refused = format!("lease {} milik gerbang asisten, diatur Adinverse Studio", a.id);
        assert_eq!(f.svc.release_lease_of(IdKind::Slot, &a.id, &h("A")).unwrap_err(), refused);
        assert_eq!(f.svc.renew_lease(&a.id, &h("A")).unwrap_err(), refused);
        assert!(slots::is_held(f.dir.path(), &fe, 1));
        assert_eq!(f.svc.list_leases(), vec![a.clone()]);
        // The in-app API still ends it.
        f.svc.release_lease(&a.id, &h("A")).unwrap();
        assert!(!slots::is_held(f.dir.path(), &fe, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn reassign_updates_holder_file() {
        let f = fx(Limits::default());
        let fe = GateName::parse("assistant:fe").unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let a = f.svc.lease_slot(fe.clone(), None, h("A"), 120, &out).await.unwrap();
        let b = LeaseHolder { session: "lain".into(), pane: "B".into() };
        let moved = f.svc.reassign_lease(&a.id, &h("A"), b.clone()).unwrap();
        assert_eq!(moved.holder, b);
        let sh = f.svc.slot_holders().into_iter().find(|s| s.gate == fe).unwrap();
        assert_eq!(sh.session.as_deref(), Some("lain"));
        assert_eq!(f.svc.holder_leases(&b), vec![moved]);
        assert!(f.svc.holder_leases(&h("A")).is_empty());
        assert_eq!(f.svc.reassign_lease(&a.id, &h("A"), h("C")).unwrap_err(), format!("lease {} milik pane lain", a.id));
    }

    #[tokio::test(start_paused = true)]
    async fn release_holder_from_agent_keeps_assistant_slot() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"pools":{"admin":["ADMIN1"]}}"#);
        let fe = GateName::parse("assistant:fe").unwrap();
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(fe.clone(), None, h("A"), 120, &out).await.unwrap();
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        f.svc.lease_accounts(pools(&["admin"]), h("A"), 5, &out).await.unwrap();
        assert_eq!(f.svc.release_holder(&h("A"), false), 2);
        assert!(slots::is_held(f.dir.path(), &fe, 1));
        assert!(!slots::is_held(f.dir.path(), &GateName::browser(), 1));
        assert_eq!(ids(&f.svc), ["s1"]);
        // The account is free again.
        f.svc.lease_accounts(pools(&["admin"]), h("B"), 5, &out).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn leases_changed_event() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"pools":{"admin":["ADMIN1"]}}"#);
        let events = |f: &Fx| -> Vec<Value> {
            f.em.0.lock().unwrap().iter().filter(|e| e.0 == EV_LEASES).map(|e| e.1.clone()).collect()
        };
        let latest = |f: &Fx| serde_json::json!({ "leases": f.svc.list_leases() });
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        assert_eq!(events(&f).len(), 1);
        assert_eq!(events(&f).last(), Some(&latest(&f)));
        f.svc.lease_accounts(pools(&["admin"]), h("B"), 5, &out).await.unwrap();
        assert_eq!(events(&f).len(), 2);
        assert_eq!(events(&f).last().unwrap()["leases"].as_array().unwrap().len(), 2);
        f.svc.release_lease("s1", &h("A")).unwrap();
        assert_eq!(events(&f).len(), 3);
        assert_eq!(events(&f).last(), Some(&latest(&f)));
        assert_eq!(f.svc.release_holder(&h("B"), true), 1);
        assert_eq!(events(&f).len(), 4);
        assert_eq!(events(&f).last().unwrap()["leases"], serde_json::json!([]));
        assert!(f.svc.release_lease("s1", &h("A")).is_err());
        assert_eq!(events(&f).len(), 4, "no change, no event");
        // Use by a holder with leases moves their expiry: also a change.
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        f.svc.touch(&h("A"));
        assert_eq!(events(&f).len(), 6);
        f.svc.touch(&h("C"));
        assert_eq!(events(&f).len(), 6, "nothing held, no event");
    }

    #[tokio::test(start_paused = true)]
    async fn release_checks_the_lease_kind() {
        let f = fx(Limits::default());
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("A"), 120, &out).await.unwrap();
        assert_eq!(f.svc.release_lease_of(IdKind::Accounts, "s1", &h("A")).unwrap_err(), "bukan lease akun: s1");
        assert_eq!(f.svc.release_lease_of(IdKind::Slot, "a1", &h("A")).unwrap_err(), "bukan lease slot: a1");
        assert_eq!(f.svc.release_lease_of(IdKind::Slot, "x", &h("A")).unwrap_err(), "bukan lease slot: x");
        f.svc.release_lease_of(IdKind::Slot, "s1", &h("A")).unwrap();
        assert!(f.svc.list_leases().is_empty());
    }

    struct FakePanes(Mutex<BTreeMap<String, Vec<(String, AgentStatus)>>>);
    impl FakePanes {
        fn with(session: &str, panes: &[&str]) -> Arc<Self> {
            let m = BTreeMap::from([(session.to_string(), panes.iter().map(|p| (p.to_string(), AgentStatus::Idle)).collect())]);
            Arc::new(Self(Mutex::new(m)))
        }
    }
    impl PaneSource for FakePanes {
        fn panes(&self, session: &str) -> Option<Vec<(String, AgentStatus)>> {
            self.0.lock().unwrap().get(session).cloned()
        }
        fn changes(&self) -> watch::Receiver<u64> {
            watch::channel(0).1
        }
    }

    #[tokio::test(start_paused = true)]
    async fn closed_pane_releases_slot_and_account() {
        let one = Limits { browser_slots: 1, ..Limits::default() };
        let f = fx(one.clone());
        f.svc.set_limits(one).unwrap();
        write_pools(&f, r#"{"pools":{"admin":["ADMIN1"]}}"#);
        f.svc.set_pane_source(FakePanes::with("kerja", &["w1:p1"]));
        let watch = f.svc.spawn_watch();
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("w1:p2"), 120, &out).await.unwrap();
        f.svc.lease_accounts(pools(&["admin"]), h("w1:p2"), 5, &out).await.unwrap();
        let (ob, _rb, _cb) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let waiter = tokio::spawn(async move { svc.lease_accounts(pools(&["admin"]), h("w1:p1"), 600, &ob).await });
        settle().await;
        assert!(!waiter.is_finished());
        tokio::time::sleep(Duration::from_secs(31)).await;
        f.tx.send(sample()).unwrap();
        let got = waiter.await.unwrap().unwrap();
        assert_eq!(got.holder, h("w1:p1"));
        assert_eq!(ids(&f.svc), [got.id]);
        assert!(!slots::is_held(f.dir.path(), &GateName::browser(), 1));
        assert_eq!(browser_usage(&f.svc), (0, 1));
        watch.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn new_lease_survives_grace() {
        let f = fx(Limits::default());
        f.svc.set_limits(Limits::default()).unwrap();
        f.svc.set_pane_source(FakePanes::with("kerja", &["w1:p1"]));
        let watch = f.svc.spawn_watch();
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_slot(GateName::browser(), None, h("w1:p2"), 120, &out).await.unwrap();
        tokio::time::sleep(Duration::from_secs(10)).await;
        f.tx.send(sample()).unwrap();
        settle().await;
        assert_eq!(ids(&f.svc), ["s1"]);
        watch.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn unattached_session_waits_for_ttl() {
        let f = fx(Limits::default());
        f.svc.set_limits(Limits::default()).unwrap();
        f.svc.set_pane_source(FakePanes::with("kerja", &[]));
        let watch = f.svc.spawn_watch();
        let (out, _r, _c) = ReplySink::test_pair(1);
        let other = LeaseHolder { session: "lain".into(), pane: "w1:p2".into() };
        f.svc.lease_slot(GateName::browser(), None, other, 120, &out).await.unwrap();
        tokio::time::sleep(Duration::from_secs(600)).await;
        f.tx.send(sample()).unwrap();
        settle().await;
        assert_eq!(ids(&f.svc), ["s1"]);
        tokio::time::sleep(Duration::from_secs(301)).await;
        f.tx.send(sample()).unwrap();
        settle().await;
        assert!(f.svc.list_leases().is_empty());
        watch.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn pool_usage_counts_accounts() {
        let f = fx(Limits::default());
        write_pools(&f, r#"{"version":1,"pools":{"admin":["ADMIN1","ADMIN2"],"bo":["BO1"]}}"#);
        f.svc.refresh_pools();
        let (out, _r, _c) = ReplySink::test_pair(1);
        f.svc.lease_accounts(pools(&["admin"]), h("w1:p2"), 60, &out).await.unwrap();
        let got: Vec<_> = f.svc.usage_view().pools.into_iter().map(|p| (p.pool, p.in_use, p.total)).collect();
        assert_eq!(got, vec![("admin".to_string(), 1, 2), ("bo".to_string(), 0, 1)]);
    }

    #[tokio::test(start_paused = true)]
    async fn broken_pools_give_empty_pool_usage() {
        let f = fx(Limits::default());
        write_pools(&f, "{");
        f.svc.refresh_pools();
        assert!(f.svc.usage_view().pools.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn reassign_keeps_pane_in_holder_file() {
        let f = fx(Limits::default());
        let (out, _r, _c) = ReplySink::test_pair(1);
        let info = f.svc.lease_slot(GateName::browser(), None, h("w1:p2"), 60, &out).await.unwrap();
        let LeaseKind::Slot { slot, .. } = info.kind else { panic!("slot lease") };
        let pane = |f: &Fx| slots::read_holder(f.dir.path(), &GateName::browser(), slot).and_then(|x| x.pane);
        assert_eq!(pane(&f).as_deref(), Some("w1:p2"));
        f.svc.reassign_lease(&info.id, &h("w1:p2"), h("w9:p1")).unwrap();
        assert_eq!(pane(&f).as_deref(), Some("w9:p1"));
    }
}
