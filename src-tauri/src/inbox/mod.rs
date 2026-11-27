//! Notification inbox: a bounded history of everything the app notified.
//! Entries are appended where a desktop notification is actually sent; nothing polls.

use crate::app::registry::{Emitter, FocusTarget};
use crate::datafile;
use crate::reminders::scheduler::{Clock, SystemClock};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const INBOX_FILE: &str = "notifications.json";
pub const INBOX_CAP: usize = 200;
pub const EV_INBOX: &str = "inbox-changed";
const VERSION: u32 = 1;
const MAX_TITLE: usize = 200;
const MAX_BODY: usize = 2000;
const MAX_PLACE: usize = 200;

/// At most `max` chars, ending in "…" when cut.
fn clip(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    AgentDone,
    AgentBlocked,
    Reminder,
    ReminderMissed,
    Alert,
    Limit,
    QueueDone,
    QueueFailed,
    Message,
}

#[derive(Debug, Clone)]
pub struct NewEntry {
    pub kind: EntryKind,
    pub title: String,
    pub body: String,
    /// "session › space"
    pub place: Option<String>,
    pub target: Option<FocusTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub at: DateTime<Local>,
    pub kind: EntryKind,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub target: Option<FocusTarget>,
    #[serde(default)]
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxFile {
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

impl Default for InboxFile {
    fn default() -> Self {
        Self { version: VERSION, entries: Vec::new() }
    }
}

impl InboxFile {
    fn unread(&self) -> usize {
        self.entries.iter().filter(|e| !e.read).count()
    }

    /// A file written by another format version reads as empty and is replaced on write.
    fn normalize(&mut self) {
        if self.version != VERSION {
            *self = Self::default();
        }
    }
}

/// Where the notifiers send entries; never fails the notification.
pub trait InboxSink: Send + Sync {
    fn record(&self, e: NewEntry);
}

pub struct Inbox {
    path: PathBuf,
    emitter: Arc<dyn Emitter>,
    clock: Arc<dyn Clock>,
}

fn base36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(D[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

impl Inbox {
    pub fn new(data_dir: &Path, emitter: Arc<dyn Emitter>) -> Arc<Self> {
        Arc::new(Self { path: data_dir.join(INBOX_FILE), emitter, clock: Arc::new(SystemClock) })
    }

    fn emit(&self, unread: usize, added: Option<&Entry>) {
        self.emitter.emit(EV_INBOX, json!({ "unread": unread, "added": added }));
    }

    pub fn record(&self, e: NewEntry) -> io::Result<Entry> {
        let at = self.clock.now();
        let stem = format!("n{}", base36(at.timestamp_millis().max(0) as u64));
        let (entry, unread) = datafile::update_json::<InboxFile, _>(&self.path, |f| {
            f.normalize();
            let mut id = stem.clone();
            let mut k = 1;
            while f.entries.iter().any(|x| x.id == id) {
                id = format!("{stem}-{k}");
                k += 1;
            }
            let entry = Entry {
                id,
                at,
                kind: e.kind,
                title: clip(e.title, MAX_TITLE),
                body: clip(e.body, MAX_BODY),
                place: e.place.map(|p| clip(p, MAX_PLACE)),
                target: e.target,
                read: false,
            };
            f.entries.push(entry.clone());
            if f.entries.len() > INBOX_CAP {
                let drop = f.entries.len() - INBOX_CAP;
                f.entries.drain(..drop);
            }
            (entry, f.unread())
        })?;
        self.emit(unread, Some(&entry));
        Ok(entry)
    }

    /// Wrong version or corrupt file reads as empty; a corrupt file is set aside.
    pub fn list(&self) -> InboxFile {
        match datafile::read_json::<InboxFile>(&self.path) {
            Ok(mut f) => {
                f.normalize();
                f
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let _ = datafile::update_json::<InboxFile, _>(&self.path, |_| ());
                InboxFile::default()
            }
            Err(_) => InboxFile::default(),
        }
    }

    /// `None` marks everything read. Returns how many entries changed.
    pub fn mark_read(&self, ids: Option<Vec<String>>) -> io::Result<usize> {
        let current = self.list();
        let wanted = |e: &Entry| !e.read && ids.as_ref().is_none_or(|ids| ids.contains(&e.id));
        if !current.entries.iter().any(wanted) {
            return Ok(0);
        }
        let (changed, unread) = datafile::update_json::<InboxFile, _>(&self.path, |f| {
            f.normalize();
            let mut n = 0;
            for e in f.entries.iter_mut().filter(|e| wanted(e)) {
                e.read = true;
                n += 1;
            }
            (n, f.unread())
        })?;
        if changed > 0 {
            self.emit(unread, None);
        }
        Ok(changed)
    }

    /// Marks the listed entries unread. Returns how many entries changed.
    pub fn mark_unread(&self, ids: Vec<String>) -> io::Result<usize> {
        let wanted = |e: &Entry| e.read && ids.contains(&e.id);
        if !self.list().entries.iter().any(wanted) {
            return Ok(0);
        }
        let (changed, unread) = datafile::update_json::<InboxFile, _>(&self.path, |f| {
            f.normalize();
            let mut n = 0;
            for e in f.entries.iter_mut().filter(|e| wanted(e)) {
                e.read = false;
                n += 1;
            }
            (n, f.unread())
        })?;
        if changed > 0 {
            self.emit(unread, None);
        }
        Ok(changed)
    }

    /// Removes the listed entries. Returns how many were removed.
    pub fn delete(&self, ids: Vec<String>) -> io::Result<usize> {
        if !self.list().entries.iter().any(|e| ids.contains(&e.id)) {
            return Ok(0);
        }
        let (removed, unread) = datafile::update_json::<InboxFile, _>(&self.path, |f| {
            f.normalize();
            let before = f.entries.len();
            f.entries.retain(|e| !ids.contains(&e.id));
            (before - f.entries.len(), f.unread())
        })?;
        if removed > 0 {
            self.emit(unread, None);
        }
        Ok(removed)
    }

    pub fn clear(&self) -> io::Result<()> {
        datafile::update_json::<InboxFile, _>(&self.path, |f| *f = InboxFile::default())?;
        self.emit(0, None);
        Ok(())
    }
}

impl InboxSink for Inbox {
    fn record(&self, e: NewEntry) {
        if let Err(err) = Inbox::record(self, e) {
            eprintln!("inbox: {err}");
        }
    }
}

/// Sink for tests and headless use.
pub struct NullInbox;

impl InboxSink for NullInbox {
    fn record(&self, _: NewEntry) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Ev(Mutex<Vec<(String, serde_json::Value)>>);
    impl Emitter for Ev {
        fn emit(&self, event: &str, payload: serde_json::Value) {
            self.0.lock().unwrap().push((event.into(), payload));
        }
    }
    impl Ev {
        fn unread(&self) -> Vec<u64> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|(e, _)| e == EV_INBOX)
                .map(|(_, p)| p["unread"].as_u64().unwrap())
                .collect()
        }
    }

    fn ne(title: &str) -> NewEntry {
        NewEntry { kind: EntryKind::Message, title: title.into(), body: String::new(), place: None, target: None }
    }

    fn fixture() -> (Arc<Inbox>, Arc<Ev>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let ev = Arc::new(Ev::default());
        (Inbox::new(dir.path(), ev.clone()), ev, dir)
    }

    #[test]
    fn caps_at_200_newest_kept() {
        let (inbox, _, _d) = fixture();
        for i in 0..205 {
            inbox.record(ne(&format!("t{i}"))).unwrap();
        }
        let f = inbox.list();
        assert_eq!(f.entries.len(), INBOX_CAP);
        assert_eq!(f.entries.first().unwrap().title, "t5");
        assert_eq!(f.entries.last().unwrap().title, "t204");
        let mut ids: Vec<_> = f.entries.iter().map(|e| e.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), INBOX_CAP, "ids are unique");
    }

    #[test]
    fn unread_and_mark_read() {
        let (inbox, ev, _d) = fixture();
        let ids: Vec<_> = (0..3).map(|i| inbox.record(ne(&format!("t{i}"))).unwrap().id).collect();
        assert_eq!(inbox.mark_read(Some(vec![ids[0].clone()])).unwrap(), 1);
        assert_eq!(inbox.mark_read(None).unwrap(), 2);
        assert_eq!(ev.unread(), vec![1, 2, 3, 2, 0]);
    }

    #[test]
    fn persists_and_tolerates_corruption() {
        let (inbox, ev, dir) = fixture();
        inbox.record(ne("a")).unwrap();
        let again = Inbox::new(dir.path(), ev.clone());
        assert_eq!(again.list().entries.len(), 1);

        let path = dir.path().join(INBOX_FILE);
        std::fs::write(&path, "{oops").unwrap();
        assert!(again.list().entries.is_empty());
        let aside = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(aside, "corrupt file set aside");

        let old = serde_json::json!({"version": 2, "entries": [{
            "id": "x", "at": "2026-11-27T09:00:00+07:00", "kind": "alert",
            "title": "t", "body": "b", "read": false
        }]});
        std::fs::write(&path, old.to_string()).unwrap();
        assert!(again.list().entries.is_empty());
        again.record(ne("new")).unwrap();
        assert_eq!(again.list().entries.len(), 1, "other version replaced on write");
    }

    #[test]
    fn long_text_is_clipped_on_char_boundaries() {
        let (inbox, _, _d) = fixture();
        let e = NewEntry {
            title: "é".repeat(500),
            body: "ü".repeat(64 * 1024),
            place: Some("p".repeat(900)),
            ..ne("x")
        };
        let got = inbox.record(e).unwrap();
        assert_eq!(got.title.chars().count(), MAX_TITLE);
        assert!(got.title.ends_with('…'));
        assert_eq!(got.body.chars().count(), MAX_BODY);
        assert_eq!(got.place.unwrap().chars().count(), MAX_PLACE);
        assert!(std::fs::metadata(inbox.path.clone()).unwrap().len() < 10_000);
    }

    #[test]
    fn mark_read_without_change_neither_writes_nor_emits() {
        let (inbox, ev, _d) = fixture();
        let id = inbox.record(ne("a")).unwrap().id;
        let before = std::fs::metadata(&inbox.path).unwrap().modified().unwrap();
        assert_eq!(inbox.mark_read(Some(vec!["nope".into()])).unwrap(), 0);
        assert_eq!(ev.unread(), vec![1], "unknown id: no emit");
        inbox.mark_read(None).unwrap();
        let after_all = std::fs::metadata(&inbox.path).unwrap().modified().unwrap();
        assert!(after_all >= before);
        assert_eq!(inbox.mark_read(None).unwrap(), 0);
        assert_eq!(inbox.mark_read(Some(vec![id])).unwrap(), 0);
        assert_eq!(std::fs::metadata(&inbox.path).unwrap().modified().unwrap(), after_all);
        assert_eq!(ev.unread(), vec![1, 0]);
    }

    #[test]
    fn clear_empties_file() {
        let (inbox, ev, _d) = fixture();
        inbox.record(ne("a")).unwrap();
        inbox.record(ne("b")).unwrap();
        inbox.clear().unwrap();
        assert!(inbox.list().entries.is_empty());
        assert_eq!(*ev.unread().last().unwrap(), 0);
    }

    #[test]
    fn mark_unread_and_delete_by_ids() {
        let (inbox, ev, _d) = fixture();
        let ids: Vec<_> = (0..4).map(|i| inbox.record(ne(&format!("t{i}"))).unwrap().id).collect();
        inbox.mark_read(None).unwrap();
        assert_eq!(inbox.mark_unread(vec![ids[0].clone(), ids[1].clone(), "nope".into()]).unwrap(), 2);
        assert_eq!(inbox.mark_unread(vec![ids[0].clone()]).unwrap(), 0, "already unread");
        assert_eq!(inbox.delete(vec![ids[1].clone(), ids[2].clone(), "nope".into()]).unwrap(), 2);
        let f = inbox.list();
        let left: Vec<_> = f.entries.iter().map(|e| (e.id.clone(), e.read)).collect();
        assert_eq!(left, vec![(ids[0].clone(), false), (ids[3].clone(), true)]);
        assert_eq!(inbox.delete(vec!["nope".into()]).unwrap(), 0);
        assert_eq!(ev.unread(), vec![1, 2, 3, 4, 0, 2, 1]);
    }
}
