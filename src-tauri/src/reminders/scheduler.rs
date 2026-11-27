//! Fires due reminders while the GUI runs. State lives in `reminders.json`; the service is the
//! single writer inside the GUI process and wakes its loop whenever something changes.

use super::store::{self, Origin, Reminder, ReminderFile};
use super::{REMINDERS_FILE, cancel_in_file, schedule_in_file};
use crate::app::Emitter;
use crate::datafile::{read_json, update_json};
use chrono::{DateTime, Duration, Local};
use serde_json::json;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

pub const EV_REMINDERS_CHANGED: &str = "reminders-changed";
/// Longest the loop sleeps without looking at the file again.
const MAX_SLEEP_SECS: i64 = 60;

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Local>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Local> {
        Local::now()
    }
}

pub trait ReminderNotifier: Send + Sync {
    fn show(&self, r: &Reminder, missed: bool);
    /// A plain message (the `notify` control request); no target, no actions.
    fn plain(&self, title: &str, body: &str);
    /// A plain message that the inbox files under `kind` (default: shown as any plain message).
    fn plain_kind(&self, _kind: crate::inbox::EntryKind, title: &str, body: &str) {
        self.plain(title, body);
    }
}

/// Notifier for tests and headless use.
pub struct NullNotifier;

impl ReminderNotifier for NullNotifier {
    fn show(&self, _: &Reminder, _: bool) {}
    fn plain(&self, _: &str, _: &str) {}
}

pub struct NullEmitter;

impl Emitter for NullEmitter {
    fn emit(&self, _: &str, _: serde_json::Value) {}
}

/// Title and body of the notification for `r`.
pub fn notification_text(r: &Reminder, missed: bool) -> (String, String) {
    let base = r.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "Pengingat".into());
    let title = if missed {
        format!("Terlewat · {} · {base}", r.at.format("%H:%M"))
    } else {
        base
    };
    (title, r.message.clone())
}

/// Corrupt file reads as empty; the next update sets it aside.
fn read_tolerant(path: &std::path::Path) -> io::Result<ReminderFile> {
    match read_json(path) {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok(ReminderFile::default()),
        other => other,
    }
}

/// True when a notification action still applies to the reminder it was shown for: same
/// id, still active, and not moved since (`at` unchanged).
pub fn action_applies(current: &[Reminder], id: &str, shown_at: DateTime<Local>) -> bool {
    current.iter().any(|r| r.id == id && r.at == shown_at)
}

impl crate::memory::MemoryNotifier for ReminderService {
    fn alert(&self, title: &str, body: &str) {
        self.notifier.plain(title, body);
    }

    fn alert_kind(&self, kind: crate::inbox::EntryKind, title: &str, body: &str) {
        self.notifier.plain_kind(kind, title, body);
    }
}

pub struct ReminderService {
    path: PathBuf,
    notifier: Arc<dyn ReminderNotifier>,
    emitter: Arc<dyn Emitter>,
    clock: Arc<dyn Clock>,
    wake: Notify,
    /// True while the loop sleeps between ticks; tests wait on it instead of timing guesses.
    idle: AtomicBool,
}

impl ReminderService {
    pub fn new(
        data_dir: &std::path::Path,
        notifier: Arc<dyn ReminderNotifier>,
        emitter: Arc<dyn Emitter>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        Arc::new(Self {
            path: data_dir.join(REMINDERS_FILE),
            notifier,
            emitter,
            clock,
            wake: Notify::new(),
            idle: AtomicBool::new(false),
        })
    }

    /// No notifications, no frontend, system clock: the file store plus wake-ups only.
    pub fn headless(data_dir: &std::path::Path) -> Arc<Self> {
        Self::new(data_dir, Arc::new(NullNotifier), Arc::new(NullEmitter), Arc::new(SystemClock))
    }

    pub fn now(&self) -> DateTime<Local> {
        self.clock.now()
    }

    pub fn notify_plain(&self, title: &str, body: &str) {
        self.notifier.plain(title, body);
    }

    /// The `notify` control request: shown as a message and kept in the inbox as one.
    pub fn notify_message(&self, title: &str, body: &str) {
        self.notifier.plain_kind(crate::inbox::EntryKind::Message, title, body);
    }

    pub fn list(&self) -> io::Result<Vec<Reminder>> {
        let f = read_tolerant(&self.path)?;
        Ok(store::active(&f).into_iter().cloned().collect())
    }

    /// Snooze/complete from a notification, only if the reminder is still the one shown.
    pub fn act_on_shown(&self, id: &str, shown_at: DateTime<Local>, snooze: bool) -> io::Result<bool> {
        if !action_applies(&self.list()?, id, shown_at) {
            return Ok(false);
        }
        if snooze { self.snooze(id, 10) } else { self.complete(id) }
    }

    fn changed(&self) {
        if let Ok(list) = self.list() {
            self.emitter.emit(EV_REMINDERS_CHANGED, json!({ "reminders": list }));
        }
        self.wake.notify_one();
    }

    pub fn add(
        &self,
        at: DateTime<Local>,
        message: String,
        title: Option<String>,
        origin: Origin,
    ) -> io::Result<Reminder> {
        let r = schedule_in_file(&self.path, at, message, title, origin, self.clock.now())?;
        self.changed();
        Ok(r)
    }

    /// False when no reminder has that id.
    pub fn cancel(&self, id: &str) -> io::Result<bool> {
        let found = cancel_in_file(&self.path, id)?;
        if found {
            self.changed();
        }
        Ok(found)
    }

    pub fn complete(&self, id: &str) -> io::Result<bool> {
        let found = update_json(&self.path, |f: &mut ReminderFile| store::complete(f, id))?;
        if found {
            self.changed();
        }
        Ok(found)
    }

    pub fn snooze(&self, id: &str, minutes: u32) -> io::Result<bool> {
        self.reschedule(id, self.clock.now() + Duration::minutes(i64::from(minutes)))
    }

    pub fn reschedule(&self, id: &str, at: DateTime<Local>) -> io::Result<bool> {
        let found = update_json(&self.path, |f: &mut ReminderFile| store::snooze(f, id, at))?;
        if found {
            self.changed();
        }
        Ok(found)
    }

    /// Fires everything due and returns how long to sleep until the next one.
    fn tick(&self, at_start: bool) -> io::Result<std::time::Duration> {
        let now = self.clock.now();
        let file = read_tolerant(&self.path)?;
        if !store::due(&file, now).is_empty() {
            let fired = update_json(&self.path, |f: &mut ReminderFile| {
                store::due(f, now)
                    .into_iter()
                    .filter_map(|(id, missed)| {
                        let r = f.reminders.iter_mut().find(|r| r.id == id)?;
                        r.fired = true;
                        Some((r.clone(), missed || at_start))
                    })
                    .collect::<Vec<_>>()
            })?;
            for (r, missed) in &fired {
                self.notifier.show(r, *missed);
            }
            if !fired.is_empty() {
                self.changed();
            }
        }
        let file = read_tolerant(&self.path)?;
        let next = file
            .reminders
            .iter()
            .filter(|r| r.state == store::ReminderState::Active && !r.fired)
            .map(|r| r.at)
            .min();
        let secs = next.map_or(MAX_SLEEP_SECS, |at| (at - self.clock.now()).num_seconds() + 1);
        Ok(std::time::Duration::from_secs(secs.clamp(1, MAX_SLEEP_SECS) as u64))
    }

    pub fn spawn(self: Arc<Self>) -> JoinHandle<()> {
        tokio::spawn(async move {
            // Cleared only after a successful tick, so a failed first read still counts as start.
            let mut at_start = true;
            loop {
                let this = self.clone();
                let start = at_start;
                let result = tokio::task::spawn_blocking(move || this.tick(start))
                    .await
                    .map_err(io::Error::other)
                    .and_then(|r| r);
                let sleep = match result {
                    Ok(d) => {
                        at_start = false;
                        d
                    }
                    Err(e) => {
                        eprintln!("pengingat: {e}");
                        std::time::Duration::from_secs(MAX_SLEEP_SECS as u64)
                    }
                };
                self.idle.store(true, Ordering::SeqCst);
                tokio::select! {
                    _ = tokio::time::sleep(sleep) => {}
                    _ = self.wake.notified() => {}
                }
                self.idle.store(false, Ordering::SeqCst);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::sync::Mutex;

    struct TestClock {
        base: DateTime<Local>,
        start: tokio::time::Instant,
    }
    impl Clock for TestClock {
        fn now(&self) -> DateTime<Local> {
            self.base + Duration::from_std(self.start.elapsed()).unwrap()
        }
    }

    #[derive(Default)]
    struct Rec(Mutex<Vec<(String, bool)>>, Mutex<Vec<(crate::inbox::EntryKind, String)>>);
    impl ReminderNotifier for Rec {
        fn show(&self, r: &Reminder, missed: bool) {
            self.0.lock().unwrap().push((r.id.clone(), missed));
        }
        fn plain(&self, _: &str, _: &str) {}
        fn plain_kind(&self, kind: crate::inbox::EntryKind, title: &str, _: &str) {
            self.1.lock().unwrap().push((kind, title.to_string()));
        }
    }
    #[test]
    fn notify_message_and_alert_kind_go_through_plain_kind() {
        use crate::inbox::EntryKind;
        use crate::memory::MemoryNotifier;
        let dir = tempfile::tempdir().unwrap();
        let rec = Arc::new(Rec::default());
        let svc = ReminderService::new(dir.path(), rec.clone(), Arc::new(NullEmitter), Arc::new(SystemClock));
        svc.notify_message("halo", "isi");
        svc.alert_kind(EntryKind::QueueFailed, "gagal", "x");
        svc.alert("biasa", "y");
        let got = rec.1.lock().unwrap().clone();
        assert_eq!(
            got,
            vec![(EntryKind::Message, "halo".to_string()), (EntryKind::QueueFailed, "gagal".to_string())]
        );
    }

    impl Rec {
        fn count(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }

    #[derive(Default)]
    struct Events(Mutex<Vec<String>>);
    impl Emitter for Events {
        fn emit(&self, event: &str, _: serde_json::Value) {
            self.0.lock().unwrap().push(event.into());
        }
    }

    fn setup() -> (Arc<ReminderService>, Arc<Rec>, Arc<Events>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let rec = Arc::new(Rec::default());
        let ev = Arc::new(Events::default());
        let clock = Arc::new(TestClock {
            base: Local.with_ymd_and_hms(2026, 11, 27, 8, 0, 0).unwrap(),
            start: tokio::time::Instant::now(),
        });
        let svc = ReminderService::new(dir.path(), rec.clone(), ev.clone(), clock);
        (svc, rec, ev, dir)
    }

    async fn advance(svc: &ReminderService, secs: u64) {
        for _ in 0..secs {
            tokio::time::advance(std::time::Duration::from_secs(1)).await;
            settle(svc).await;
        }
    }

    /// Lets the loop run, then waits (bounded, real time) until it is asleep again.
    async fn settle(svc: &ReminderService) {
        for _ in 0..3 {
            tokio::task::yield_now().await;
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !svc.idle.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn fires_on_time_once() {
        let (svc, rec, _ev, _d) = setup();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        svc.add(svc.now() + Duration::seconds(90), "m".into(), None, Origin::default()).unwrap();
        advance(&svc, 89).await;
        assert_eq!(rec.count(), 0);
        advance(&svc, 2).await;
        assert_eq!(*rec.0.lock().unwrap(), vec![(svc.list().unwrap()[0].id.clone(), false)]);
        advance(&svc, 120).await;
        assert_eq!(rec.count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn missed_on_start_labelled() {
        let (svc, rec, _ev, _d) = setup();
        let past = svc.now() - Duration::hours(2);
        schedule_in_file(&svc.path, past, "m".into(), None, Origin::default(), past).unwrap();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        let shown = rec.0.lock().unwrap().clone();
        assert_eq!(shown.len(), 1);
        assert!(shown[0].1);
    }

    #[tokio::test(start_paused = true)]
    async fn every_due_at_start_is_missed_even_if_seconds_late() {
        let (svc, rec, _ev, _d) = setup();
        let at = svc.now() - Duration::seconds(5);
        schedule_in_file(&svc.path, at, "m".into(), None, Origin::default(), at).unwrap();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        assert_eq!(rec.0.lock().unwrap().iter().map(|x| x.1).collect::<Vec<_>>(), vec![true]);
    }

    #[tokio::test(start_paused = true)]
    async fn failed_first_tick_still_counts_as_start() {
        let (svc, rec, _ev, _d) = setup();
        std::fs::create_dir(&svc.path).unwrap();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        std::fs::remove_dir(&svc.path).unwrap();
        let at = svc.now() - Duration::seconds(5);
        schedule_in_file(&svc.path, at, "m".into(), None, Origin::default(), at).unwrap();
        svc.wake.notify_one();
        settle(&svc).await;
        assert_eq!(rec.0.lock().unwrap().iter().map(|x| x.1).collect::<Vec<_>>(), vec![true]);
    }

    #[tokio::test(start_paused = true)]
    async fn runtime_late_over_a_minute_is_missed() {
        let (svc, rec, _ev, _d) = setup();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        let now = svc.now();
        // Added directly in the file, as if the machine slept past it: due 2 min ago.
        schedule_in_file(&svc.path, now - Duration::seconds(120), "m".into(), None, Origin::default(), now).unwrap();
        svc.wake.notify_one();
        settle(&svc).await;
        assert_eq!(rec.0.lock().unwrap().iter().map(|x| x.1).collect::<Vec<_>>(), vec![true]);
    }

    #[tokio::test(start_paused = true)]
    async fn reminder_added_after_spawn_fires_before_sixty_seconds() {
        let (svc, rec, _ev, _d) = setup();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        svc.add(svc.now() + Duration::seconds(5), "m".into(), None, Origin::default()).unwrap();
        advance(&svc, 7).await;
        assert_eq!(rec.0.lock().unwrap().iter().map(|x| x.1).collect::<Vec<_>>(), vec![false]);
    }

    #[tokio::test(start_paused = true)]
    async fn corrupt_file_reads_as_empty_and_scheduler_survives() {
        let (svc, rec, _ev, _d) = setup();
        std::fs::write(&svc.path, b"{not json").unwrap();
        assert!(svc.list().unwrap().is_empty());
        let _h = svc.clone().spawn();
        settle(&svc).await;
        svc.add(svc.now() + Duration::seconds(5), "m".into(), None, Origin::default()).unwrap();
        advance(&svc, 7).await;
        assert_eq!(rec.count(), 1);
    }

    #[test]
    fn action_applies_only_to_same_instance() {
        let at = Local.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let r = Reminder {
            id: "a".into(),
            at,
            message: "m".into(),
            title: None,
            origin: Origin::default(),
            created: at,
            state: store::ReminderState::Active,
            fired: true,
        };
        assert!(action_applies(std::slice::from_ref(&r), "a", at));
        assert!(!action_applies(std::slice::from_ref(&r), "a", at + Duration::minutes(10)));
        assert!(!action_applies(&[], "a", at));
        assert!(!action_applies(&[r], "b", at));
    }

    #[tokio::test(start_paused = true)]
    async fn snooze_fires_again_after_ten_minutes() {
        let (svc, rec, _ev, _d) = setup();
        let _h = svc.clone().spawn();
        settle(&svc).await;
        let r = svc.add(svc.now() + Duration::seconds(5), "m".into(), None, Origin::default()).unwrap();
        advance(&svc, 7).await;
        assert_eq!(rec.count(), 1);
        assert!(svc.snooze(&r.id, 10).unwrap());
        advance(&svc, 599).await;
        assert_eq!(rec.count(), 1);
        advance(&svc, 3).await;
        assert_eq!(rec.count(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn changes_emit_and_complete_cancel_report_missing() {
        let (svc, _rec, ev, _d) = setup();
        let r = svc.add(svc.now() + Duration::hours(1), "m".into(), None, Origin::default()).unwrap();
        assert!(svc.complete(&r.id).unwrap());
        assert!(svc.list().unwrap().is_empty());
        assert!(!svc.cancel("nope").unwrap());
        assert!(!svc.reschedule("nope", svc.now()).unwrap());
        let events = ev.0.lock().unwrap().clone();
        assert_eq!(events, vec![EV_REMINDERS_CHANGED; 2]);
    }

    #[test]
    fn text_titles() {
        let at = Local.with_ymd_and_hms(2026, 11, 27, 9, 5, 0).unwrap();
        let mut r = Reminder {
            id: "a".into(),
            at,
            message: "cek build".into(),
            title: None,
            origin: Origin::default(),
            created: at,
            state: store::ReminderState::Active,
            fired: false,
        };
        assert_eq!(notification_text(&r, false), ("Pengingat".into(), "cek build".into()));
        assert_eq!(notification_text(&r, true).0, "Terlewat · 09:05 · Pengingat");
        r.title = Some("Deploy".into());
        assert_eq!(notification_text(&r, false).0, "Deploy");
    }
}
