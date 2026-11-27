//! GUI-side gate: leases heavy slots to `adinverse-studio heavy` clients and keeps waiters.
//!
//! Event driven: waiters are re-evaluated (`pump`) on every new memory sample, limit change,
//! lease release, state change and user answer; there is no polling loop. Waiters are served
//! in FIFO order per kind, so a big job at the head is never starved by smaller ones behind
//! it. A lease lives exactly as long as its `SlotGuard`; the control handler holds the guard
//! until the client's connection closes.
//!
//! Slots in use = this GUI's leases plus slot lock files held by processes it did not grant
//! (local-mode CLIs, or CLIs granted by an earlier GUI run). Those are probed on every
//! sample and once more before a grant.

use super::lease::{LeaseBook, LeaseHolder, LeaseInfo};
use super::lease_ops::LeaseRes;
use super::slots;
use super::GateName;
use super::rules::{Decision, GateState, HoldReason, Need, decide, gate_level, override_confirms, reason_text, swap_info};
use crate::app::Emitter;
use crate::control::server::MAX_INFLIGHT_TOTAL;
use crate::control::{Reply, ReplySink};
use crate::datafile::update_json;
use crate::memory::sampler::gb_text;
use crate::queue::scheduler::PaneSource;
use crate::memory::{LIMITS_FILE, Limits, LimitsCache, Sample, SharedLimits};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

pub const EV_LIMIT_REACHED: &str = "limit-reached";
/// An asked waiter left (granted, hung up, timed out): the dialog drops it.
pub const EV_LIMIT_CLEARED: &str = "limit-cleared";
/// Slots in use, their holders and the leases changed (sent only when the view differs).
pub const EV_GATE_USAGE: &str = "gate-usage";
/// At most one desktop notification per this interval, however many waiters are held.
pub const NOTIFY_EVERY_MS: u64 = 60_000;

/// Desktop notification for a held waiter (the newest one's label and reason).
pub trait LimitNotifier: Send + Sync {
    fn limit_reached(&self, label: &str, reason: &str);
}
/// A waiting client gets a `Waiting` reply this often.
pub const WAITING_EVERY: Duration = Duration::from_secs(30);
/// Longest `WaitCapacity` wait.
pub const MAX_CAPACITY_WAIT_S: u64 = 600;
/// Waiters beyond this are denied (same bound as requests in flight on the control socket).
pub const MAX_WAITERS: usize = MAX_INFLIGHT_TOTAL;
/// Without waiters, slot files held by other processes are probed this often (status only;
/// a grant always probes its slot first).
const IDLE_PROBE_EVERY: Duration = Duration::from_secs(15);

pub struct Waiter {
    pub id: String,
    pub label: String,
    pub need: Need,
    pub since_ms: u64,
    /// The pane that waits, when the client said so.
    pub holder: Option<LeaseHolder>,
    /// Set by the user ("Lanjut sekali ini"); never set automatically.
    pub override_once: bool,
    /// `limit-reached` was emitted for this waiter.
    pub asked: bool,
    /// The waiter gives up on its own (bounded wait): it never opens the dialog.
    pub deadline: bool,
    answered: bool,
    reason: HoldReason,
    tx: Option<oneshot::Sender<SlotGuard>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LimitAnswer {
    Hold,
    OverrideOnce,
    RaiseLimits(Limits),
}

/// A granted lease. Dropping a slot lease frees its slot and re-evaluates the waiters.
/// For slot leases `gate` and `slot` are set; `slot` is the real slot number: the client
/// locks `<gate>.slot<n>.lock` while its command runs.
pub struct SlotGuard {
    svc: Option<Arc<GateService>>,
    pub gate: Option<GateName>,
    pub slot: Option<u8>,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        if let (Some(svc), Some(g), Some(n)) = (self.svc.take(), self.gate.take(), self.slot) {
            svc.release_slot_number(&g, n);
        }
    }
}

impl std::fmt::Debug for SlotGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlotGuard").field("gate", &self.gate).field("slot", &self.slot).finish()
    }
}

#[derive(Debug)]
pub enum Outcome {
    Granted(SlotGuard),
    /// The client hung up while waiting.
    Closed,
    TimedOut(String),
    Denied(String),
}

pub struct GateService {
    state: Mutex<GateState>,
    waiters: Mutex<Vec<Waiter>>,
    limits: RwLock<Limits>,
    sample: watch::Receiver<Sample>,
    pub(super) emitter: Arc<dyn Emitter>,
    pub(super) data_dir: PathBuf,
    clock: fn() -> u64,
    notifier: Mutex<Option<Arc<dyn LimitNotifier>>>,
    last_notified_ms: Mutex<Option<u64>>,
    seq: AtomicU64,
    /// One book per gate. Locked after `state` and `waiters`.
    slots: Mutex<BTreeMap<GateName, SlotBook>>,
    /// The GUI's one `limits.json` cache, refreshed by the sampler.
    shared_limits: Mutex<Option<Arc<SharedLimits>>>,
    /// Slot and account leases held by panes. Locked after `slots`; resources that leave
    /// the book are dropped after this lock is released (dropping a `SlotGuard` pumps).
    pub(super) leases: Mutex<LeaseBook<LeaseRes>>,
    /// An account lease left the book: account waiters pick again.
    pub(super) accounts_changed: Notify,
    /// Where the panes of a session come from, to end the leases of closed panes.
    pub(super) pane_source: Mutex<Option<Arc<dyn PaneSource>>>,
    /// Last `gate-usage` payload sent, so unchanged views are not sent again.
    last_usage: Mutex<Option<GateUsageView>>,
    /// Accounts per pool from `pools.json`, read at start and on each account lease, never in `pump`.
    pool_sizes: Mutex<BTreeMap<String, u32>>,
}

#[derive(Default)]
struct SlotBook {
    /// Slots leased by this GUI.
    own: BTreeSet<u8>,
    /// Slot files held by other processes (last probe).
    external: BTreeSet<u8>,
}

impl SlotBook {
    fn used(&self) -> BTreeSet<u8> {
        self.own.union(&self.external).copied().collect()
    }

    fn in_use(&self) -> u8 {
        u8::try_from(self.used().len()).unwrap_or(u8::MAX)
    }
}

pub(super) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// A command waiting this long for a slot gets the "Batas tercapai" dialog: the slot may be
/// kept by a daemon the earlier command left behind, which never frees it.
pub const SLOT_ASK_AFTER_MS: u64 = 120_000;

/// Hold reasons worth a "Batas tercapai" dialog and notification: memory (level, CRITICAL,
/// too little available even with swap), and full slots of any gate once a command has
/// waited `SLOT_ASK_AFTER_MS`. A waiter with its own deadline never asks. The queue's active
/// limit waits silently with its status in the panel; no sample yet, a paused queue and the
/// launch gap resolve on their own.
fn dialog_worthy(need: &Need, r: &HoldReason, waited_ms: u64, has_deadline: bool) -> bool {
    match (need, r) {
        _ if has_deadline => false,
        (Need::Capacity { .. }, _) => false,
        (_, HoldReason::Level(_) | HoldReason::MinAvail { .. }) => true,
        (Need::Slot { .. }, HoldReason::Slots { .. }) => waited_ms >= SLOT_ASK_AFTER_MS,
        _ => false,
    }
}

/// A slot in use and who holds it, for the queue panel.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotHolder {
    pub gate: GateName,
    pub slot: u8,
    /// `slots::holder_text`, when the holder file can be read.
    pub holder: Option<String>,
    /// Herdr session of the caller; `None` when unknown.
    pub session: Option<String>,
    /// Herdr pane of the caller (from the holder file, or the lease holder); `None` when unknown.
    pub pane: Option<String>,
}

/// A command waiting for a slot, for the Studio sidebar.
#[derive(serde::Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WaiterView {
    pub gate: GateName,
    pub holder: Option<LeaseHolder>,
    /// 1-based place in the FIFO of that gate.
    pub position: u32,
    pub since_ms: u64,
}

/// Accounts of one pool and how many are leased.
#[derive(serde::Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PoolUsage {
    pub pool: String,
    pub in_use: u32,
    pub total: u32,
}

/// Slots in use of one gate, for the panel.
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GateUsage {
    pub gate: GateName,
    pub in_use: u8,
    pub slots: u8,
}

/// Everything the status bar shows about gates, in one payload.
#[derive(serde::Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GateUsageView {
    pub gates: Vec<GateUsage>,
    pub holders: Vec<SlotHolder>,
    pub leases: Vec<LeaseInfo>,
    pub waiters: Vec<WaiterView>,
    pub pools: Vec<PoolUsage>,
}

/// Removes its waiter when the waiting future ends for any reason (grant, hang-up,
/// timeout, cancellation).
struct Registration<'a> {
    svc: &'a Arc<GateService>,
    id: String,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        let removed = {
            let mut ws = lock(&self.svc.waiters);
            ws.iter().position(|w| w.id == self.id).map(|i| ws.remove(i))
        };
        if let Some(w) = &removed {
            if w.asked {
                self.svc.emitter.emit(EV_LIMIT_CLEARED, json!({ "waiterId": w.id }));
            }
        }
        if removed.is_some() {
            // A head waiter leaving may unblock the ones behind it.
            self.svc.pump();
        }
    }
}

impl GateService {
    pub fn new(sample: watch::Receiver<Sample>, emitter: Arc<dyn Emitter>, data_dir: PathBuf) -> Arc<Self> {
        let limits = Limits::load(&data_dir);
        Self::with_limits(sample, emitter, data_dir, limits)
    }

    pub fn with_limits(
        sample: watch::Receiver<Sample>,
        emitter: Arc<dyn Emitter>,
        data_dir: PathBuf,
        limits: Limits,
    ) -> Arc<Self> {
        Self::with_clock(sample, emitter, data_dir, limits, crate::memory::sampler::now_ms)
    }

    /// `clock` gives milliseconds; tests pass one that follows tokio's paused time.
    pub fn with_clock(
        sample: watch::Receiver<Sample>,
        emitter: Arc<dyn Emitter>,
        data_dir: PathBuf,
        limits: Limits,
        clock: fn() -> u64,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(GateState::default()),
            waiters: Mutex::new(Vec::new()),
            limits: RwLock::new(limits),
            sample,
            emitter,
            data_dir,
            clock,
            notifier: Mutex::new(None),
            last_notified_ms: Mutex::new(None),
            seq: AtomicU64::new(0),
            slots: Mutex::new(BTreeMap::new()),
            shared_limits: Mutex::new(None),
            leases: Mutex::new(LeaseBook::default()),
            accounts_changed: Notify::new(),
            pane_source: Mutex::new(None),
            last_usage: Mutex::new(None),
            pool_sizes: Mutex::new(BTreeMap::new()),
        })
    }

    /// Uses the sampler's `limits.json` cache instead of reading the file itself.
    pub fn set_shared_limits(&self, l: Arc<SharedLimits>) {
        *lock(&self.shared_limits) = Some(l);
    }

    /// Re-evaluates the waiters on every new sample; also picks up `limits.json` edits and
    /// ends expired leases. Slot files are probed on every sample only while someone waits,
    /// else every 15 s.
    /// Holds only a weak reference, so it ends with the service or the sampler.
    pub fn spawn_watch(self: &Arc<Self>) -> JoinHandle<()> {
        let weak: Weak<Self> = Arc::downgrade(self);
        let mut rx = self.sample.clone();
        let dir = self.data_dir.clone();
        tokio::spawn(async move {
            let mut cache = LimitsCache::default();
            let mut probed: Option<Instant> = None;
            while rx.changed().await.is_ok() {
                let Some(svc) = weak.upgrade() else { return };
                let shared = lock(&svc.shared_limits).clone();
                let l = match shared {
                    Some(s) => s.current(),
                    None => cache.get(&dir),
                };
                let changed = *svc.limits.read().unwrap_or_else(|p| p.into_inner()) != l;
                if changed {
                    *svc.limits.write().unwrap_or_else(|p| p.into_inner()) = l;
                }
                let waiting = !lock(&svc.waiters).is_empty();
                if waiting || changed || probed.is_none_or(|t| t.elapsed() >= IDLE_PROBE_EVERY) {
                    svc.refresh_external();
                    probed = Some(Instant::now());
                }
                svc.expire_leases();
                svc.reap_gone_panes();
                svc.pump();
            }
        })
    }

    pub fn set_notifier(&self, n: Arc<dyn LimitNotifier>) {
        *lock(&self.notifier) = Some(n);
    }

    /// Notifies for the newest of `asks`, unless one went out in the last 60 s.
    fn notify_asks(&self, asks: &[serde_json::Value]) {
        let Some(last) = asks.last() else { return };
        let Some(n) = lock(&self.notifier).clone() else { return };
        let now = (self.clock)();
        {
            let mut at = lock(&self.last_notified_ms);
            if at.is_some_and(|t| now.saturating_sub(t) < NOTIFY_EVERY_MS) {
                return;
            }
            *at = Some(now);
        }
        n.limit_reached(last["label"].as_str().unwrap_or(""), last["reason"].as_str().unwrap_or(""));
    }

    pub fn limits(&self) -> Limits {
        self.limits.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// The gate's clock (ms), the time base of `GateState::last_launch_ms`.
    pub fn now_ms(&self) -> u64 {
        (self.clock)()
    }

    pub fn state(&self) -> GateState {
        lock(&self.state).clone()
    }

    /// Changes the shared state (queue counters, pause) and re-evaluates the waiters.
    pub fn update_state(self: &Arc<Self>, f: impl FnOnce(&mut GateState)) {
        f(&mut lock(&self.state));
        self.pump();
    }

    /// Validates, saves `limits.json` (atomic, locked) and only then applies the limits.
    pub fn set_limits(self: &Arc<Self>, l: Limits) -> Result<(), String> {
        let total = self.sample.borrow().total_mb;
        l.validate((total > 0).then_some(total))?;
        update_json::<Limits, _>(&self.data_dir.join(LIMITS_FILE), |x| *x = l.clone()).map_err(|e| e.to_string())?;
        *self.limits.write().unwrap_or_else(|p| p.into_inner()) = l;
        self.pump();
        Ok(())
    }

    /// The user's answer to the "Batas tercapai" dialog of `waiter_id`. A raise that cannot be
    /// validated or saved changes nothing and returns the error. After a raise every waiter is
    /// asked afresh if it is still held.
    pub fn answer(self: &Arc<Self>, waiter_id: &str, a: LimitAnswer) -> Result<(), String> {
        if let LimitAnswer::RaiseLimits(l) = a {
            let total = self.sample.borrow().total_mb;
            l.validate((total > 0).then_some(total))?;
            self.set_limits(l)?;
            // Dialogs drop these waiters first; those still held are then asked again.
            let reset: Vec<String> = lock(&self.waiters)
                .iter_mut()
                .filter_map(|w| {
                    let was = w.asked;
                    w.asked = false;
                    w.answered = false;
                    was.then(|| w.id.clone())
                })
                .collect();
            for id in reset {
                self.emitter.emit(EV_LIMIT_CLEARED, json!({ "waiterId": id }));
            }
            self.pump();
            return Ok(());
        }
        {
            let mut ws = lock(&self.waiters);
            if let Some(w) = ws.iter_mut().find(|w| w.id == waiter_id) {
                w.answered = true;
                if a == LimitAnswer::OverrideOnce {
                    w.override_once = true;
                }
            }
        }
        self.pump();
        Ok(())
    }

    fn release_slot_number(self: &Arc<Self>, gate: &GateName, n: u8) {
        {
            let mut st = lock(&self.state);
            let mut books = lock(&self.slots);
            let book = books.entry(gate.clone()).or_default();
            book.own.remove(&n);
            st.in_use.insert(gate.clone(), book.in_use());
        }
        // The command tree may still hold the slot file after the client hung up.
        self.refresh_external();
        self.pump();
    }

    /// Built-in gates, gates with a limit entry, and every gate with a book or a waiter.
    pub fn known_gates(&self) -> BTreeSet<GateName> {
        let mut gates: BTreeSet<GateName> = [GateName::heavy(), GateName::browser()].into();
        gates.extend(self.limits().gate_slots.keys().filter_map(|k| GateName::parse(k).ok()));
        gates.extend(lock(&self.waiters).iter().filter_map(|w| match &w.need {
            Need::Slot { gate, .. } => Some(gate.clone()),
            _ => None,
        }));
        gates.extend(lock(&self.slots).keys().cloned());
        gates
    }

    /// Probes the slot lock files this GUI did not lease, for every known gate. Does not
    /// re-evaluate by itself.
    pub fn refresh_external(&self) {
        let limits = self.limits();
        for gate in self.known_gates() {
            let own = lock(&self.slots).get(&gate).map(|b| b.own.clone()).unwrap_or_default();
            let held = slots::held_slots(&self.data_dir, &gate, limits.slots_for(&gate), &own);
            let mut books = lock(&self.slots);
            let book = books.entry(gate).or_default();
            let own = book.own.clone();
            book.external = held.difference(&own).copied().collect();
        }
    }

    /// Slots in use per known gate.
    pub fn usage(&self) -> Vec<GateUsage> {
        let limits = self.limits();
        let gates = self.known_gates();
        let books = lock(&self.slots);
        gates
            .into_iter()
            .map(|gate| GateUsage {
                in_use: books.get(&gate).map_or(0, SlotBook::in_use),
                slots: limits.slots_for(&gate),
                gate,
            })
            .collect()
    }

    pub fn usage_view(&self) -> GateUsageView {
        GateUsageView {
            gates: self.usage(),
            holders: self.slot_holders(),
            leases: self.list_leases(),
            waiters: self.waiter_views(),
            pools: self.pool_usage(),
        }
    }

    /// Waiters for a slot, oldest first, numbered within their gate.
    fn waiter_views(&self) -> Vec<WaiterView> {
        let mut next: BTreeMap<GateName, u32> = BTreeMap::new();
        lock(&self.waiters)
            .iter()
            .filter_map(|w| match &w.need {
                Need::Slot { gate, .. } => {
                    let n = next.entry(gate.clone()).or_insert(0);
                    *n += 1;
                    Some(WaiterView { gate: gate.clone(), holder: w.holder.clone(), position: *n, since_ms: w.since_ms })
                }
                _ => None,
            })
            .collect()
    }

    fn pool_usage(&self) -> Vec<PoolUsage> {
        let sizes = lock(&self.pool_sizes).clone();
        let held = lock(&self.leases).held_accounts();
        sizes
            .into_iter()
            .map(|(pool, total)| {
                let in_use = held.iter().filter(|(p, _)| *p == pool).count();
                PoolUsage { pool, in_use: u32::try_from(in_use).unwrap_or(u32::MAX), total }
            })
            .collect()
    }

    pub(super) fn set_pool_sizes(&self, all: &super::accounts::Pools) {
        *lock(&self.pool_sizes) =
            all.iter().map(|(p, a)| (p.clone(), u32::try_from(a.len()).unwrap_or(u32::MAX))).collect();
    }

    /// Reads `pools.json` into the cached pool sizes; a broken or missing file leaves none.
    pub fn refresh_pools(&self) {
        match super::accounts::load_pools(&self.data_dir) {
            Ok(all) => self.set_pool_sizes(&all),
            Err(e) => {
                eprintln!("{e}");
                lock(&self.pool_sizes).clear();
            }
        }
    }

    /// Sends `gate-usage` when the view differs from the last one sent.
    pub(super) fn emit_usage(&self) {
        let v = self.usage_view();
        {
            let mut last = lock(&self.last_usage);
            if last.as_ref() == Some(&v) {
                return;
            }
            *last = Some(v.clone());
        }
        if let Ok(payload) = serde_json::to_value(&v) {
            self.emitter.emit(EV_GATE_USAGE, payload);
        }
    }

    /// Current reason text and whether a dialog is open for the waiter. Full slots name
    /// their holders (of that gate only).
    fn waiter_status(&self, id: &str) -> Option<(String, bool)> {
        let (reason, awaiting) = lock(&self.waiters)
            .iter()
            .find(|w| w.id == id)
            .map(|w| (w.reason.clone(), w.asked && !w.answered))?;
        let mut text = reason_text(&reason);
        if let HoldReason::Slots { gate, .. } = &reason {
            let used = lock(&self.slots).get(gate).map(SlotBook::used).unwrap_or_default();
            text.push_str(&slots::holders_suffix(&self.data_dir, gate, used));
        }
        Some((text, awaiting))
    }

    /// Slots in use (leased here or held by other processes) of every gate and their
    /// holders, ordered by gate then slot.
    pub fn slot_holders(&self) -> Vec<SlotHolder> {
        let used: Vec<(GateName, BTreeSet<u8>)> = lock(&self.slots).iter().map(|(g, b)| (g.clone(), b.used())).collect();
        used.into_iter()
            .flat_map(|(gate, slots_used)| {
                slots_used.into_iter().map(move |slot| (gate.clone(), slot))
            })
            .map(|(gate, slot)| {
                let file = slots::read_holder(&self.data_dir, &gate, slot);
                SlotHolder {
                    holder: file.as_ref().map(|h| slots::holder_text(h, slots::pid_alive(h.pid))),
                    session: file.as_ref().and_then(|h| h.session.clone()),
                    pane: file.and_then(|h| h.pane),
                    gate,
                    slot,
                }
            })
            .collect()
    }

    /// Grants every waiter the rules allow, in FIFO order per kind. Grants are handed over
    /// after the locks are released: a grant whose receiver is gone drops its guard, which
    /// calls back into `pump`.
    pub fn pump(self: &Arc<Self>) {
        let sample = self.sample.borrow().clone();
        let limits = self.limits();
        let now = (self.clock)();
        let mut grants = Vec::new();
        let mut asks = Vec::new();
        let mut cleared = Vec::new();
        {
            let mut st = lock(&self.state);
            let mut ws = lock(&self.waiters);
            let mut books = lock(&self.slots);
            st.clamp_clock(now);
            for (g, b) in books.iter() {
                st.in_use.insert(g.clone(), b.in_use());
            }
            // FIFO head per gate: a full `heavy` never holds back `browser`.
            let mut heads: BTreeMap<GateName, HoldReason> = BTreeMap::new();
            let mut head_queue: Option<HoldReason> = None;
            let mut i = 0;
            while i < ws.len() {
                let w = &mut ws[i];
                let d = decide(&w.need, &sample, &st, &limits, now);
                // Capacity waiters take nothing, so they never wait behind each other.
                let gate = match &w.need {
                    Need::Slot { gate, .. } => Some(gate.clone()),
                    _ => None,
                };
                let ahead_reason = match (&gate, &w.need) {
                    (Some(g), _) => heads.get(g).cloned(),
                    (None, Need::QueueTask) => head_queue.clone(),
                    _ => None,
                };
                let grant = w.override_once || (matches!(d, Decision::Allow { .. }) && ahead_reason.is_none());
                if grant {
                    let mut slot = None;
                    if let Some(g) = &gate {
                        let book = books.entry(g.clone()).or_default();
                        // Lowest free number; may lie above the slot count only on override.
                        let used = book.used();
                        let Some(n) = (1..=u8::MAX).find(|n| !used.contains(n)) else {
                            i += 1;
                            continue;
                        };
                        if slots::is_held(&self.data_dir, g, n) {
                            // Taken since the last probe: count it and decide this waiter again.
                            book.external.insert(n);
                            st.in_use.insert(g.clone(), book.in_use());
                            continue;
                        }
                        book.own.insert(n);
                        st.in_use.insert(g.clone(), book.in_use());
                        slot = Some(n);
                    }
                    let mut w = ws.remove(i);
                    if w.asked {
                        cleared.push(w.id.clone());
                    }
                    let guard = SlotGuard { svc: gate.is_some().then(|| self.clone()), gate, slot };
                    grants.push((w.tx.take(), guard));
                    continue;
                }
                let reason = match d {
                    Decision::Hold { reason } => reason,
                    // Allowed on its own but queued behind an earlier waiter.
                    Decision::Allow { .. } => ahead_reason.clone().unwrap_or(HoldReason::NoSample),
                };
                if ahead_reason.is_none() {
                    match (&gate, &w.need) {
                        (Some(g), _) => {
                            heads.insert(g.clone(), reason.clone());
                        }
                        (None, Need::QueueTask) => head_queue = Some(reason.clone()),
                        _ => {}
                    }
                }
                if !w.asked && dialog_worthy(&w.need, &reason, now.saturating_sub(w.since_ms), w.deadline) {
                    w.asked = true;
                    let si = swap_info(&sample, &w.need, &limits);
                    let lv = gate_level(&sample, &limits);
                    asks.push(json!({
                        "waiterId": w.id,
                        "label": w.label,
                        "reason": reason_text(&reason),
                        "level": lv,
                        "availGb": gb_text(sample.avail_mb),
                        "swapFreeGb": gb_text(sample.swap_free_mb),
                        "fitsWithSwap": si.fits_with_swap,
                        "confirms": override_confirms(lv, &si),
                    }));
                }
                w.reason = reason;
                i += 1;
            }
        }
        for (tx, guard) in grants {
            if let Some(tx) = tx {
                // Err: the waiting side is gone; dropping the guard frees the slot.
                let _ = tx.send(guard);
            }
        }
        for id in cleared {
            self.emitter.emit(EV_LIMIT_CLEARED, json!({ "waiterId": id }));
        }
        self.notify_asks(&asks);
        for ev in asks {
            self.emitter.emit(EV_LIMIT_REACHED, ev);
        }
        self.emit_usage();
    }

    /// Waits for `need`, sending `Waiting` right away and every 30 s while held. `None`
    /// when the client hung up or too many are waiting (then `Denied` was sent).
    pub async fn acquire(self: &Arc<Self>, need: Need, label: String, out: ReplySink) -> Option<SlotGuard> {
        self.acquire_as(need, label, None, out).await
    }

    /// `acquire` for a client that named the pane it waits for.
    pub async fn acquire_as(
        self: &Arc<Self>,
        need: Need,
        label: String,
        holder: Option<LeaseHolder>,
        out: ReplySink,
    ) -> Option<SlotGuard> {
        match self.wait_as(need, label, holder, &out, None).await {
            Outcome::Granted(g) => Some(g),
            Outcome::Denied(reason) | Outcome::TimedOut(reason) => {
                out.send(Reply::Denied { reason }).await;
                None
            }
            Outcome::Closed => None,
        }
    }

    pub async fn wait(self: &Arc<Self>, need: Need, label: String, out: &ReplySink, deadline: Option<Instant>) -> Outcome {
        self.wait_as(need, label, None, out, deadline).await
    }

    pub async fn wait_as(
        self: &Arc<Self>,
        need: Need,
        label: String,
        holder: Option<LeaseHolder>,
        out: &ReplySink,
        deadline: Option<Instant>,
    ) -> Outcome {
        let (tx, mut rx) = oneshot::channel();
        let is_slot = matches!(need, Need::Slot { .. });
        let has_deadline = deadline.is_some();
        let id = format!("w{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1);
        {
            let mut ws = lock(&self.waiters);
            if ws.len() >= MAX_WAITERS {
                return Outcome::Denied("terlalu banyak perintah menunggu".into());
            }
            ws.push(Waiter {
                id: id.clone(),
                label,
                need,
                since_ms: (self.clock)(),
                holder,
                override_once: false,
                asked: false,
                deadline: has_deadline,
                answered: false,
                reason: HoldReason::NoSample,
                tx: Some(tx),
            });
        }
        let _reg = Registration { svc: self, id: id.clone() };
        if is_slot {
            // The idle probe may be up to 15 s old.
            self.refresh_external();
        }
        self.pump();
        let mut tick = tokio::time::interval(WAITING_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let expired = async {
            match deadline {
                Some(d) => tokio::time::sleep_until(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(expired);
        loop {
            tokio::select! {
                biased;
                g = &mut rx => {
                    return match g {
                        Ok(g) => Outcome::Granted(g),
                        Err(_) => Outcome::Denied("gerbang ditutup".into()),
                    };
                }
                _ = out.closed() => return Outcome::Closed,
                _ = &mut expired => {
                    let reason = self.waiter_status(&id).map(|s| s.0).unwrap_or_default();
                    return Outcome::TimedOut(reason);
                }
                _ = tick.tick() => {
                    let Some((reason, awaiting_user)) = self.waiter_status(&id) else { continue };
                    out.send(Reply::Waiting { reason, awaiting_user }).await;
                }
            }
        }
    }

    /// Serves a slot request of `gate`: holds the lease until the client's connection closes.
    pub async fn serve_slot(
        self: &Arc<Self>,
        gate: GateName,
        expect_mb: Option<u64>,
        label: String,
        holder: Option<LeaseHolder>,
        out: ReplySink,
    ) {
        let Some(guard) = self.acquire_as(Need::Slot { gate, expect_mb }, label, holder, out.clone()).await else { return };
        if out.send(Reply::Granted { slot: guard.slot.unwrap_or(1) }).await {
            out.closed().await;
        }
        drop(guard);
    }

    /// Serves `WaitCapacity`: waits at most `timeout_s` (clamped to 600), holds nothing.
    pub async fn serve_capacity(self: &Arc<Self>, expect_mb: u64, timeout_s: u64, out: ReplySink) {
        let deadline = Instant::now() + Duration::from_secs(timeout_s.min(MAX_CAPACITY_WAIT_S));
        let reply = match self.wait(Need::Capacity { expect_mb }, "wait_for_capacity".into(), &out, Some(deadline)).await {
            Outcome::Granted(_) => Reply::Granted { slot: 0 },
            Outcome::TimedOut(reason) | Outcome::Denied(reason) => Reply::Denied { reason },
            Outcome::Closed => return,
        };
        out.send(reply).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ReplyFrame;
    use serde_json::Value;
    use tokio::sync::mpsc;

    #[derive(Default)]
    struct VecEmitter(Mutex<Vec<(String, Value)>>, Mutex<Vec<Value>>);
    impl Emitter for VecEmitter {
        fn emit(&self, event: &str, payload: Value) {
            if event == EV_GATE_USAGE {
                lock(&self.1).push(payload);
                return;
            }
            lock(&self.0).push((event.into(), payload));
        }
    }

    fn sample(avail: u64) -> Sample {
        Sample { at_ms: 1, avail_mb: avail, total_mb: 32768, swap_free_mb: 0, ..Sample::default() }
    }

    struct Fx {
        svc: Arc<GateService>,
        tx: watch::Sender<Sample>,
        em: Arc<VecEmitter>,
        _dir: tempfile::TempDir,
    }

    fn fx(s: Sample) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = watch::channel(s);
        let em = Arc::new(VecEmitter::default());
        let svc = GateService::with_limits(rx, em.clone(), dir.path().to_path_buf(), Limits::default());
        Fx { svc, tx, em, _dir: dir }
    }

    fn set(f: &Fx, s: Sample) {
        f.tx.send(s).unwrap();
        f.svc.pump();
    }

    async fn next(rx: &mut mpsc::Receiver<ReplyFrame>) -> Reply {
        rx.recv().await.expect("reply").reply
    }

    fn heavy() -> Need {
        Need::Slot { gate: GateName::heavy(), expect_mb: None }
    }

    fn waiter_ids(svc: &GateService) -> Vec<String> {
        lock(&svc.waiters).iter().map(|w| w.id.clone()).collect()
    }

    /// Lets spawned tasks run until they block.
    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn waiters_listed_with_holder_and_position() {
        let dir = tempfile::tempdir().unwrap();
        let (_tx, rx) = watch::channel(sample(20000));
        let em = Arc::new(VecEmitter::default());
        let limits = Limits { heavy_slots: 1, ..Limits::default() };
        let svc = GateService::with_limits(rx, em, dir.path().to_path_buf(), limits);
        let (o0, _r0, _c0) = ReplySink::test_pair(1);
        let first = svc.acquire(heavy(), "first".into(), o0).await.unwrap();
        let who = super::super::lease::LeaseHolder { session: "kerja".into(), pane: "w1:p2".into() };
        let (oa, _ra, _ca) = ReplySink::test_pair(2);
        let (ob, _rb, _cb) = ReplySink::test_pair(3);
        let (sa, sb) = (svc.clone(), svc.clone());
        let a = tokio::spawn({
            let who = who.clone();
            async move { sa.acquire_as(heavy(), "a".into(), Some(who), oa).await }
        });
        settle().await;
        let b = tokio::spawn(async move { sb.acquire(heavy(), "b".into(), ob).await });
        settle().await;
        let ws = svc.usage_view().waiters;
        let shape: Vec<_> = ws.iter().map(|w| (w.gate.clone(), w.holder.clone(), w.position)).collect();
        assert_eq!(shape, vec![(GateName::heavy(), Some(who), 1), (GateName::heavy(), None, 2)]);
        drop(first);
        let a_guard = a.await.unwrap().unwrap();
        settle().await;
        let ws = svc.usage_view().waiters;
        let shape: Vec<_> = ws.iter().map(|w| (w.gate.clone(), w.holder.clone(), w.position)).collect();
        assert_eq!(shape, vec![(GateName::heavy(), None, 1)]);
        drop(a_guard);
        drop(b.await.unwrap().unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn slot_holder_reports_pane() {
        let f = fx(sample(9000));
        slots::write_holder(f._dir.path(), &GateName::heavy(), 1, std::process::id(), "cargo test", Some("kerja"), Some("w1:p2")).unwrap();
        let (out, mut rx, closed) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.serve_slot(GateName::heavy(), None, "x".into(), None, out).await });
        assert_eq!(next(&mut rx).await, Reply::Granted { slot: 1 });
        assert_eq!(f.svc.slot_holders()[0].pane.as_deref(), Some("w1:p2"));
        closed.send(true).unwrap();
        h.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn usage_event_only_on_change() {
        let f = fx(sample(9000));
        let count = |f: &Fx| lock(&f.em.1).len();
        f.svc.pump();
        f.svc.pump();
        assert_eq!(count(&f), 1);
        let (out, _r, _c) = ReplySink::test_pair(1);
        let holder = super::super::lease::LeaseHolder { session: "kerja".into(), pane: "w1:p2".into() };
        f.svc.lease_slot(GateName::browser(), None, holder, 60, &out).await.unwrap();
        assert!(count(&f) >= 2);
        let last = lock(&f.em.1).last().cloned().unwrap();
        assert_eq!(last["leases"].as_array().unwrap().len(), 1);
        assert_eq!(last["holders"][0]["gate"], "browser");
        let n = count(&f);
        f.svc.pump();
        assert_eq!(count(&f), n, "unchanged view is not sent again");
    }

    #[tokio::test(start_paused = true)]
    async fn slot_released_when_guard_dropped() {
        let f = fx(sample(9000));
        let (out_a, _ra, _ca) = ReplySink::test_pair(1);
        let a = f.svc.acquire(heavy(), "a".into(), out_a).await.unwrap();
        assert_eq!(a.slot, Some(1));
        set(&f, sample(7000)); // TIGHT: slot 2 needs OK
        let (out_b, mut rb, _cb) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let b = tokio::spawn(async move { svc.acquire(heavy(), "b".into(), out_b).await });
        assert_eq!(next(&mut rb).await, Reply::Waiting { reason: "memori TIGHT".into(), awaiting_user: true });
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 1);
        drop(a);
        let b = b.await.unwrap().unwrap();
        assert_eq!(b.slot, Some(1));
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 1);
        drop(b);
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_line_every_30s_and_override() {
        let f = fx(sample(3000));
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let t0 = Instant::now();
        let h = tokio::spawn(async move { svc.acquire(heavy(), "build".into(), out).await });
        let mut at = Vec::new();
        for _ in 0..3 {
            assert_eq!(next(&mut rx).await, Reply::Waiting { reason: "memori CRITICAL".into(), awaiting_user: true });
            at.push((Instant::now() - t0).as_secs());
        }
        assert_eq!(at, [0, 30, 60]);
        // One dialog per waiter, with the swap fields for Task 9.
        let evs = lock(&f.em.0).clone();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].0, EV_LIMIT_REACHED);
        assert_eq!(evs[0].1["label"], "build");
        assert_eq!(evs[0].1["level"], "CRITICAL");
        assert_eq!(evs[0].1["availGb"], "2,9");
        assert_eq!(evs[0].1["confirms"], 2);
        // Nothing changes on its own: still held, never auto-overridden.
        tokio::time::sleep(Duration::from_secs(600)).await;
        assert!(!h.is_finished());
        let id = waiter_ids(&f.svc).pop().unwrap();
        assert_eq!(evs[0].1["waiterId"], id);
        f.svc.answer(&id, LimitAnswer::OverrideOnce).unwrap();
        let g = h.await.unwrap().unwrap();
        assert_eq!(g.slot, Some(1));
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 1);
    }

    struct Rec(Mutex<Vec<(String, String)>>);
    impl LimitNotifier for Rec {
        fn limit_reached(&self, l: &str, r: &str) {
            lock(&self.0).push((l.into(), r.into()));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn notification_throttled_and_cleared_event_on_leave() {
        let f = fx(sample(3000));
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        f.svc.set_notifier(rec.clone());
        let mut hs = Vec::new();
        for n in ["a", "b", "c"] {
            let (out, rx, c) = ReplySink::test_pair(1);
            let svc = f.svc.clone();
            let label = n.to_string();
            hs.push(tokio::spawn(async move {
                let _keep = (rx, c);
                svc.acquire(heavy(), label, out).await
            }));
            settle().await;
        }
        let evs: Vec<_> = lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_REACHED).cloned().collect();
        assert_eq!(evs.len(), 3, "backend still asks per waiter; the UI coalesces");
        assert_eq!(lock(&rec.0).len(), 1, "one notification within 60 s");
        let id = waiter_ids(&f.svc)[0].clone();
        hs[0].abort();
        settle().await;
        let cleared: Vec<_> = lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_CLEARED).cloned().collect();
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].1["waiterId"], id);
    }

    #[tokio::test(start_paused = true)]
    async fn only_memory_reasons_open_the_dialog() {
        let f = fx(sample(20000));
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        f.svc.set_notifier(rec.clone());
        let reached = |f: &Fx| lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_REACHED).count();
        // Slots full (2/2): the third waits silently.
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let (o2, _r2, _c2) = ReplySink::test_pair(2);
        let a = f.svc.acquire(heavy(), "a".into(), o1).await.unwrap();
        let b = f.svc.acquire(heavy(), "b".into(), o2).await.unwrap();
        let (o3, mut r3, _c3) = ReplySink::test_pair(3);
        let svc = f.svc.clone();
        let c = tokio::spawn(async move { svc.acquire(heavy(), "c".into(), o3).await });
        assert_eq!(next(&mut r3).await, Reply::Waiting { reason: "slot heavy penuh (2/2)".into(), awaiting_user: false });
        // Queue at its active limit: silent too.
        f.svc.update_state(|g| g.queue_active = 2);
        let (o4, _r4, _c4) = ReplySink::test_pair(4);
        let svc = f.svc.clone();
        let q = tokio::spawn(async move { svc.wait(Need::QueueTask, "q".into(), &o4, None).await });
        settle().await;
        assert_eq!(reached(&f), 0);
        assert!(lock(&rec.0).is_empty());
        // Memory drops to TIGHT: the queue waiter now holds for memory and is asked.
        set(&f, sample(7000));
        settle().await;
        assert_eq!(reached(&f), 1, "TIGHT holds the queue task: dialog");
        assert_eq!(lock(&rec.0).len(), 1);
        // CRITICAL is checked before the slots: now the heavy waiter is asked too.
        set(&f, sample(3000));
        settle().await;
        assert_eq!(reached(&f), 2, "CRITICAL holds the heavy waiter: dialog");
        // An expected size beyond what is free (swap question) also asks.
        let (o5, _r5, _c5) = ReplySink::test_pair(5);
        set(&f, sample(20000));
        drop(a);
        drop(b);
        settle().await;
        let svc = f.svc.clone();
        let big = tokio::spawn(async move { svc.acquire(Need::Slot { gate: GateName::heavy(), expect_mb: Some(30_000) }, "big".into(), o5).await });
        settle().await;
        assert_eq!(reached(&f), 3, "MinAvail asks");
        c.abort();
        q.abort();
        big.abort();
    }

    static SLOW_CLOCK: AtomicU64 = AtomicU64::new(1_000);
    fn slow_clock() -> u64 {
        SLOW_CLOCK.load(Ordering::SeqCst)
    }

    #[tokio::test(start_paused = true)]
    async fn slot_wait_names_holders_and_asks_after_two_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let (_tx, rx) = watch::channel(sample(20000));
        let em = Arc::new(VecEmitter::default());
        let svc = GateService::with_clock(rx, em.clone(), dir.path().to_path_buf(), Limits::default(), slow_clock);
        let reached = || lock(&em.0).iter().filter(|e| e.0 == EV_LIMIT_REACHED).count();
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let (o2, _r2, _c2) = ReplySink::test_pair(2);
        let _a = svc.acquire(heavy(), "a".into(), o1).await.unwrap();
        let _b = svc.acquire(heavy(), "b".into(), o2).await.unwrap();
        // The command on slot 1 started a daemon and ended; the daemon keeps the slot.
        slots::write_holder(dir.path(), &GateName::heavy(), 1, std::process::id(), "sccache --start-server", Some("s1"), None).unwrap();
        let (o3, mut r3, _c3) = ReplySink::test_pair(3);
        let s3 = svc.clone();
        let c = tokio::spawn(async move { s3.acquire(heavy(), "c".into(), o3).await });
        let Reply::Waiting { reason, awaiting_user } = next(&mut r3).await else { panic!() };
        assert!(reason.starts_with("slot heavy penuh (2/2) · dipegang: sccache --start-server (pid "), "{reason}");
        assert!(!awaiting_user);
        assert_eq!(reached(), 0, "a short slot wait stays silent");
        assert_eq!(
            svc.slot_holders().iter().map(|h| (h.slot, h.holder.is_some())).collect::<Vec<_>>(),
            vec![(1, true), (2, false)]
        );
        assert_eq!(svc.slot_holders()[0].session.as_deref(), Some("s1"));
        SLOW_CLOCK.fetch_add(SLOT_ASK_AFTER_MS, Ordering::SeqCst);
        svc.pump();
        settle().await;
        assert_eq!(reached(), 1, "two minutes on full slots: dialog");
        let id = waiter_ids(&svc)[0].clone();
        assert!(svc.waiter_status(&id).unwrap().1);
        // "Lanjut sekali ini": a slot number above the slot count.
        svc.answer(&id, LimitAnswer::OverrideOnce).unwrap();
        settle().await;
        assert_eq!(c.await.unwrap().unwrap().slot, Some(3));
    }

    async fn held(f: &Fx, labels: &[&str]) -> Vec<tokio::task::JoinHandle<Option<SlotGuard>>> {
        let mut hs = Vec::new();
        for n in labels {
            let (out, rx, c) = ReplySink::test_pair(1);
            let svc = f.svc.clone();
            let label = n.to_string();
            hs.push(tokio::spawn(async move {
                let _keep = (rx, c);
                svc.acquire(heavy(), label, out).await
            }));
            settle().await;
        }
        hs
    }

    #[tokio::test(start_paused = true)]
    async fn override_grants_only_the_answered_waiter() {
        let f = fx(sample(3000));
        let hs = held(&f, &["a", "b"]).await;
        let ids = waiter_ids(&f.svc);
        f.svc.answer(&ids[1], LimitAnswer::OverrideOnce).unwrap();
        settle().await;
        assert!(hs[1].is_finished());
        assert!(!hs[0].is_finished());
        assert_eq!(waiter_ids(&f.svc), vec![ids[0].clone()]);
        // The one left is still unanswered, so it keeps `awaiting_user`.
        assert!(f.svc.waiter_status(&ids[0]).unwrap().1);
    }

    #[tokio::test(start_paused = true)]
    async fn grant_emits_cleared_for_asked_waiter() {
        let f = fx(sample(3000));
        let hs = held(&f, &["a"]).await;
        let id = waiter_ids(&f.svc)[0].clone();
        set(&f, sample(9000));
        settle().await;
        assert!(hs[0].is_finished());
        let cleared: Vec<_> = lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_CLEARED).cloned().collect();
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].1["waiterId"], id);
    }

    #[tokio::test(start_paused = true)]
    async fn invalid_raise_changes_nothing() {
        let f = fx(sample(3000));
        let _hs = held(&f, &["a"]).await;
        let id = waiter_ids(&f.svc)[0].clone();
        let bad = Limits { heavy_slots: 0, ..Limits::default() };
        assert!(f.svc.answer(&id, LimitAnswer::RaiseLimits(bad.clone())).is_err());
        assert_eq!(f.svc.limits(), Limits::default());
        assert!(f.svc.set_limits(bad).is_err());
        assert_eq!(Limits::load(f._dir.path()), Limits::default());
        assert!(f.svc.waiter_status(&id).unwrap().1, "still unanswered");
    }

    #[tokio::test(start_paused = true)]
    async fn raise_asks_still_held_waiters_again() {
        let f = fx(sample(3000));
        let _hs = held(&f, &["a", "b"]).await;
        let reached = |f: &Fx| lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_REACHED).count();
        assert_eq!(reached(&f), 2);
        let ids = waiter_ids(&f.svc);
        f.svc.answer(&ids[0], LimitAnswer::RaiseLimits(Limits { queue_gap_s: 60, ..Limits::default() })).unwrap();
        assert_eq!(reached(&f), 4, "both still held, asked again");
        let order: Vec<&str> = lock(&f.em.0).iter().map(|e| e.0.as_str()).collect::<Vec<_>>().iter().map(|x| if *x == EV_LIMIT_CLEARED { "c" } else { "r" }).collect();
        assert_eq!(order.join(""), "rrccrr", "cleared before the re-ask");
    }

    #[tokio::test(start_paused = true)]
    async fn hold_answer_keeps_waiting_without_awaiting_user() {
        let f = fx(sample(3000));
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.acquire(heavy(), "x".into(), out).await });
        assert!(matches!(next(&mut rx).await, Reply::Waiting { awaiting_user: true, .. }));
        f.svc.answer(&waiter_ids(&f.svc)[0], LimitAnswer::Hold).unwrap();
        assert!(matches!(next(&mut rx).await, Reply::Waiting { awaiting_user: false, .. }));
        assert!(!h.is_finished());
        assert_eq!(lock(&f.em.0).len(), 1, "no second dialog");
        // Memory recovers: granted by the new sample alone.
        set(&f, sample(9000));
        assert_eq!(h.await.unwrap().unwrap().slot, Some(1));
    }

    #[tokio::test(start_paused = true)]
    async fn raise_limits_saves_file_and_applies() {
        let f = fx(sample(7000));
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.acquire(Need::Slot { gate: GateName::heavy(), expect_mb: Some(4000) }, "x".into(), out).await });
        assert!(matches!(next(&mut rx).await, Reply::Waiting { .. }));
        let l = Limits { heavy_margin_mb: 1000, ..Limits::default() };
        f.svc.answer(&waiter_ids(&f.svc)[0], LimitAnswer::RaiseLimits(l.clone())).unwrap();
        assert!(h.await.unwrap().is_some());
        assert_eq!(Limits::load(f._dir.path()), l);
        assert_eq!(f.svc.limits(), l);
    }

    #[tokio::test(start_paused = true)]
    async fn no_sample_waits_silently_then_decides_on_first_sample() {
        let f = fx(Sample::default());
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let watch = f.svc.spawn_watch();
        let h = tokio::spawn(async move { svc.acquire(heavy(), "x".into(), out).await });
        assert_eq!(next(&mut rx).await, Reply::Waiting { reason: "memori belum terbaca".into(), awaiting_user: false });
        assert!(lock(&f.em.0).is_empty(), "no dialog without a sample");
        f.tx.send(sample(9000)).unwrap(); // only the watcher re-evaluates
        assert_eq!(h.await.unwrap().unwrap().slot, Some(1));
        watch.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn client_hangup_while_waiting_removes_waiter_and_while_leased_frees_slot() {
        let f = fx(sample(3000));
        let (out, mut rx, closed) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.serve_slot(GateName::heavy(), None, "x".into(), None, out).await });
        assert!(matches!(next(&mut rx).await, Reply::Waiting { .. }));
        closed.send(true).unwrap();
        h.await.unwrap();
        assert!(waiter_ids(&f.svc).is_empty());

        set(&f, sample(9000));
        let (out, mut rx, closed) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.serve_slot(GateName::heavy(), None, "x".into(), None, out).await });
        assert_eq!(next(&mut rx).await, Reply::Granted { slot: 1 });
        settle().await;
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 1);
        assert!(!h.is_finished(), "lease held while connected");
        closed.send(true).unwrap();
        h.await.unwrap();
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn fifo_head_blocks_later_heavy_waiters() {
        let f = fx(sample(9000));
        let (o0, _r0, _c0) = ReplySink::test_pair(0);
        let a = f.svc.acquire(heavy(), "a".into(), o0).await.unwrap();
        // Head needs 8000 + 4096: held; a small job behind it must not jump ahead.
        let (o1, mut r1, _c1) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let big = tokio::spawn(async move { svc.acquire(Need::Slot { gate: GateName::heavy(), expect_mb: Some(8000) }, "big".into(), o1).await });
        assert!(matches!(next(&mut r1).await, Reply::Waiting { .. }));
        let (o2, mut r2, _c2) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let small = tokio::spawn(async move { svc.acquire(heavy(), "small".into(), o2).await });
        assert!(matches!(next(&mut r2).await, Reply::Waiting { .. }));
        assert!(!small.is_finished());
        // Head fits now: it gets slot 2, the small one waits for a free slot.
        set(&f, sample(13000));
        let big = big.await.unwrap().unwrap();
        assert_eq!(big.slot, Some(2));
        settle().await;
        assert!(!small.is_finished());
        drop(a);
        let small = small.await.unwrap().unwrap();
        assert_eq!(small.slot, Some(1), "lowest free slot");
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 2);
        drop((big, small));
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn capacity_waits_without_a_slot_and_times_out() {
        let f = fx(sample(5000));
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let t0 = Instant::now();
        let h = tokio::spawn(async move { svc.serve_capacity(2000, 1, out).await });
        assert!(matches!(next(&mut rx).await, Reply::Waiting { awaiting_user: false, .. }));
        assert_eq!(next(&mut rx).await, Reply::Denied { reason: "tersedia 4,9 GB, butuh 6,0 GB".into() });
        assert_eq!((Instant::now() - t0).as_secs(), 1);
        h.await.unwrap();
        assert!(waiter_ids(&f.svc).is_empty());
        assert!(lock(&f.em.0).is_empty(), "capacity waits never open a dialog");
        // Timeout clamps to 600 s.
        let (out, mut rx, _c) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let t0 = Instant::now();
        tokio::spawn(async move { svc.serve_capacity(2000, 99_999, out).await });
        loop {
            if let Reply::Denied { .. } = next(&mut rx).await {
                break;
            }
        }
        assert_eq!((Instant::now() - t0).as_secs(), 600);
        // Granted holds nothing.
        set(&f, sample(9000));
        let (out, mut rx, _c) = ReplySink::test_pair(3);
        f.svc.serve_capacity(2000, 5, out).await;
        assert_eq!(next(&mut rx).await, Reply::Granted { slot: 0 });
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn waiter_count_is_capped() {
        let f = fx(sample(3000));
        let mut keep = Vec::new();
        for i in 0..MAX_WAITERS {
            let (out, rx, c) = ReplySink::test_pair(i as u64);
            let svc = f.svc.clone();
            keep.push((tokio::spawn(async move { svc.acquire(heavy(), "x".into(), out).await }), rx, c));
        }
        settle().await;
        assert_eq!(waiter_ids(&f.svc).len(), MAX_WAITERS);
        let (out, mut rx, _c) = ReplySink::test_pair(9999);
        assert!(f.svc.acquire(heavy(), "x".into(), out).await.is_none());
        assert_eq!(next(&mut rx).await, Reply::Denied { reason: "terlalu banyak perintah menunggu".into() });
    }

    #[tokio::test(start_paused = true)]
    async fn unpause_and_state_changes_reevaluate_queue_waiters() {
        let f = fx(sample(10000));
        f.svc.update_state(|g| g.paused = true);
        let (out, mut rx, _c) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let h = tokio::spawn(async move { svc.acquire(Need::QueueTask, "t".into(), out).await });
        assert_eq!(next(&mut rx).await, Reply::Waiting { reason: "antrian dijeda".into(), awaiting_user: false });
        f.svc.update_state(|g| g.paused = false);
        assert_eq!(h.await.unwrap().unwrap().slot, None);
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn restarted_gui_counts_slot_files_held_by_running_clis() {
        let f = fx(sample(20000));
        // A CLI from an earlier GUI run (or local mode) still runs with slot 1.
        let held = slots::try_lock_slot(f._dir.path(), &GateName::heavy(), 1).unwrap().unwrap();
        f.svc.refresh_external();
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let a = f.svc.acquire(heavy(), "a".into(), o1).await.unwrap();
        assert_eq!(a.slot, Some(2));
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 2);
        let (o2, mut r2, _c2) = ReplySink::test_pair(2);
        let svc = f.svc.clone();
        let b = tokio::spawn(async move { svc.acquire(heavy(), "b".into(), o2).await });
        // Full slots wait silently: no dialog, so nobody is asked.
        assert_eq!(next(&mut r2).await, Reply::Waiting { reason: "slot heavy penuh (2/2)".into(), awaiting_user: false });
        // That CLI ends: the next probe frees its slot.
        drop(held);
        f.svc.refresh_external();
        f.svc.pump();
        assert_eq!(b.await.unwrap().unwrap().slot, Some(1));
        drop(a);
    }

    #[tokio::test(start_paused = true)]
    async fn slot_taken_since_last_probe_is_skipped_at_grant() {
        let f = fx(sample(20000));
        // Locked after the last probe: the grant-time check must catch it.
        let held = slots::try_lock_slot(f._dir.path(), &GateName::heavy(), 1).unwrap().unwrap();
        let (o, _r, _c) = ReplySink::test_pair(1);
        let a = f.svc.acquire(heavy(), "a".into(), o).await.unwrap();
        assert_eq!(a.slot, Some(2));
        // Extra slot files above the slot count still count as used.
        let h7 = slots::try_lock_slot(f._dir.path(), &GateName::heavy(), 7).unwrap().unwrap();
        f.svc.refresh_external();
        f.svc.pump();
        assert_eq!(f.svc.state().in_use_of(&GateName::heavy()), 3);
        drop((held, h7, a));
    }

    #[tokio::test(start_paused = true)]
    async fn future_launch_stamp_is_clamped_in_state() {
        let f = fx(sample(10000));
        f.svc.update_state(|g| g.last_launch_ms = Some(u64::MAX));
        assert!(f.svc.state().last_launch_ms.unwrap() < u64::MAX);
    }

    fn browser() -> Need {
        Need::Slot { gate: GateName::browser(), expect_mb: None }
    }

    #[tokio::test(start_paused = true)]
    async fn heavy_head_does_not_block_browser() {
        let f = fx(sample(20000));
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let (o2, _r2, _c2) = ReplySink::test_pair(2);
        let _a = f.svc.acquire(heavy(), "a".into(), o1).await.unwrap();
        let _b = f.svc.acquire(heavy(), "b".into(), o2).await.unwrap();
        let (o3, mut r3, _c3) = ReplySink::test_pair(3);
        let svc = f.svc.clone();
        let c = tokio::spawn(async move { svc.acquire(heavy(), "c".into(), o3).await });
        assert!(matches!(next(&mut r3).await, Reply::Waiting { .. }));
        let (o4, _r4, _c4) = ReplySink::test_pair(4);
        let g = f.svc.acquire(browser(), "br".into(), o4).await.unwrap();
        assert_eq!(g.slot, Some(1));
        assert_eq!(g.gate, Some(GateName::browser()));
        assert!(!c.is_finished(), "heavy waiter keeps waiting");
    }

    #[tokio::test(start_paused = true)]
    async fn browser_slots_full_then_freed() {
        let dir = tempfile::tempdir().unwrap();
        let (_tx, rx) = watch::channel(sample(20000));
        let em = Arc::new(VecEmitter::default());
        let limits = Limits { browser_slots: 1, ..Limits::default() };
        let svc = GateService::with_limits(rx, em, dir.path().to_path_buf(), limits);
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let a = svc.acquire(browser(), "a".into(), o1).await.unwrap();
        let (o2, mut r2, _c2) = ReplySink::test_pair(2);
        let s2 = svc.clone();
        let b = tokio::spawn(async move { s2.acquire(browser(), "b".into(), o2).await });
        let Reply::Waiting { reason, .. } = next(&mut r2).await else { panic!() };
        assert!(reason.starts_with("slot browser penuh (1/1)"), "{reason}");
        drop(a);
        assert_eq!(b.await.unwrap().unwrap().slot, Some(1));
    }

    #[tokio::test(start_paused = true)]
    async fn external_browser_lock_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let (_tx, rx) = watch::channel(sample(20000));
        let em = Arc::new(VecEmitter::default());
        let limits = Limits { browser_slots: 1, ..Limits::default() };
        let svc = GateService::with_limits(rx, em, dir.path().to_path_buf(), limits);
        let _held = slots::try_lock_slot(dir.path(), &GateName::browser(), 1).unwrap().unwrap();
        svc.refresh_external();
        assert!(svc.usage().contains(&GateUsage { gate: GateName::browser(), in_use: 1, slots: 1 }));
        let (o, mut r, _c) = ReplySink::test_pair(1);
        let s2 = svc.clone();
        let h = tokio::spawn(async move { s2.acquire(browser(), "x".into(), o).await });
        assert!(matches!(next(&mut r).await, Reply::Waiting { .. }));
        assert!(!h.is_finished());
        assert_eq!(svc.slot_holders().iter().map(|h| (h.gate.clone(), h.slot)).collect::<Vec<_>>(), vec![(GateName::browser(), 1)]);
    }

    #[tokio::test(start_paused = true)]
    async fn usage_lists_builtin_gates() {
        let f = fx(sample(20000));
        assert_eq!(
            f.svc.usage(),
            vec![
                GateUsage { gate: GateName::browser(), in_use: 0, slots: 4 },
                GateUsage { gate: GateName::heavy(), in_use: 0, slots: 2 },
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn deadline_waiter_never_asks() {
        let f = fx(sample(3000));
        let (o1, _r1, _c1) = ReplySink::test_pair(1);
        let svc = f.svc.clone();
        let deadline = Instant::now() + Duration::from_secs(300);
        let w = tokio::spawn(async move { svc.wait(browser(), "br".into(), &o1, Some(deadline)).await });
        settle().await;
        let reached = |f: &Fx| lock(&f.em.0).iter().filter(|e| e.0 == EV_LIMIT_REACHED).count();
        assert_eq!(reached(&f), 0, "waiter with a deadline never opens the dialog");
        let _hs = held(&f, &["h"]).await;
        assert_eq!(reached(&f), 1, "no deadline still asks");
        w.abort();
    }
}
