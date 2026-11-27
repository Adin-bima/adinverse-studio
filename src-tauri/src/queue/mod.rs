//! Agent task queue: tasks wait in `queue.json` and are launched as coding agents in new
//! herdr spaces or worktrees when the memory gate allows. Without the GUI the CLI and MCP
//! only write the file; the GUI's scheduler picks the tasks up when it starts.

pub mod launch;
pub mod model;
pub mod scheduler;

pub use launch::{HerdrApi, launch};
pub use model::{QUEUE_FILE, QueueFile, QueuedTask, TaskSpec, TaskState, on_status, validate_spec};

use crate::datafile::{read_json, update_json_with};
use chrono::{DateTime, Local};
use std::io;
use std::path::Path;

/// Reply to cancelling a task that already holds a slot.
pub const RUNNING_MESSAGE: &str = "task sedang jalan, hentikan agent-nya di pane";

/// GUI reply when it runs without a queue; callers then use the file.
pub const NOT_RUNNING_MESSAGE: &str = "antrian belum berjalan";

/// A corrupt `queue.json` is never read as empty: agents of tasks it listed may still run.
pub const CORRUPT_MESSAGE: &str =
    "File antrian rusak (queue.json): buka Adinverse Studio lalu lanjutkan antrian untuk memulihkannya";

pub fn not_found_message(id: &str) -> String {
    format!("Task {id} tidak ditemukan")
}

pub fn io_err(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::InvalidData {
        return CORRUPT_MESSAGE.into();
    }
    format!("gagal membaca/menulis {QUEUE_FILE}: {e}")
}

/// At most this many tasks wait at once; more is a runaway script, not a plan.
pub const MAX_QUEUED: usize = 100;
pub const FULL_MESSAGE: &str = "Antrian penuh (maks 100)";

/// Appends a validated spec; returns the task and its position among queued tasks.
pub fn add_task(f: &mut QueueFile, spec: TaskSpec, now: DateTime<Local>) -> Result<(QueuedTask, usize), String> {
    if f.queued() >= MAX_QUEUED {
        return Err(FULL_MESSAGE.into());
    }
    let t = QueuedTask {
        id: model::new_id(now, &f.tasks),
        spec,
        state: TaskState::Queued,
        created: now,
        launched: None,
        finished: None,
        workspace_id: None,
        pane_id: None,
        seen_working: false,
        agent_ready: false,
        message: None,
    };
    f.tasks.push(t.clone());
    f.prune();
    let pos = f.position(&t.id).unwrap_or(1);
    Ok((t, pos))
}

pub const UNKNOWN_STATE_MESSAGE: &str =
    "status tugas tidak dikenal (versi lebih baru?) — tidak bisa dibatalkan di versi ini";

/// Only queued tasks can be cancelled; a running one is stopped in its pane.
pub fn cancel_task(f: &mut QueueFile, id: &str, now: DateTime<Local>) -> Result<(), String> {
    let Some(t) = f.get_mut(id) else { return Err(not_found_message(id)) };
    match &t.state {
        TaskState::Queued => {
            t.state = TaskState::Cancelled;
            t.finished = Some(now);
            Ok(())
        }
        TaskState::Launching | TaskState::Active => Err(RUNNING_MESSAGE.to_string()),
        // Written by a newer version: it may still hold an agent, so it is not "done".
        TaskState::Unknown => Err(UNKNOWN_STATE_MESSAGE.to_string()),
        _ => Err(format!("Task {id} sudah selesai")),
    }
}

/// Without the GUI: changes the file; a corrupt file is left alone and reported.
fn update_file<R>(path: &Path, f: impl FnOnce(&mut QueueFile) -> R) -> Result<R, String> {
    update_json_with(path, || None, f).map(|(r, _)| r).map_err(io_err)
}

/// Validates `spec` and appends it; returns the task and its position among queued tasks.
pub fn add_in_file(path: &Path, spec: TaskSpec, now: DateTime<Local>) -> Result<(QueuedTask, usize), String> {
    let spec = validate_spec(spec)?;
    update_file(path, |f| add_task(f, spec, now))?
}

pub fn cancel_in_file(path: &Path, id: &str, now: DateTime<Local>) -> Result<(), String> {
    update_file(path, |f| cancel_task(f, id, now))?
}

pub fn list_in_file(path: &Path) -> Result<Vec<QueuedTask>, String> {
    read_json::<QueueFile>(path).map(|f| f.tasks).map_err(io_err)
}

/// `<id>  <state>  <title>` per task; "Antrian kosong" when there is none.
pub fn list_lines(tasks: &[QueuedTask]) -> String {
    if tasks.is_empty() {
        return "Antrian kosong".into();
    }
    tasks
        .iter()
        .map(|t| format!("{}  {}  {}", t.id, t.state.label(), t.spec.title))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn added_line(t: &QueuedTask, position: usize) -> String {
    format!("Task {} masuk antrian (posisi {position})", t.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datafile::update_json;

    fn spec(cwd: &Path, title: &str) -> TaskSpec {
        TaskSpec {
            title: title.into(),
            prompt: "balas OK lalu berhenti".into(),
            session: "hs-p2c".into(),
            cwd: cwd.to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn add_list_cancel_in_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(QUEUE_FILE);
        let now = Local::now();
        let (a, pa) = add_in_file(&path, spec(dir.path(), "satu"), now).unwrap();
        let (b, pb) = add_in_file(&path, spec(dir.path(), "dua"), now).unwrap();
        assert_eq!((pa, pb), (1, 2));
        assert_ne!(a.id, b.id);
        assert_eq!(added_line(&b, pb), format!("Task {} masuk antrian (posisi 2)", b.id));
        let list = list_in_file(&path).unwrap();
        assert_eq!(list_lines(&list), format!("{}  antre  satu\n{}  antre  dua", a.id, b.id));
        cancel_in_file(&path, &a.id, now).unwrap();
        assert_eq!(cancel_in_file(&path, &a.id, now).unwrap_err(), format!("Task {} sudah selesai", a.id));
        assert_eq!(cancel_in_file(&path, "tx", now).unwrap_err(), "Task tx tidak ditemukan");
        update_json(&path, |f: &mut QueueFile| f.get_mut(&b.id).unwrap().state = TaskState::Active).unwrap();
        assert_eq!(cancel_in_file(&path, &b.id, now).unwrap_err(), RUNNING_MESSAGE);
        update_json(&path, |f: &mut QueueFile| f.get_mut(&b.id).unwrap().state = TaskState::Unknown).unwrap();
        assert_eq!(cancel_in_file(&path, &b.id, now).unwrap_err(), UNKNOWN_STATE_MESSAGE);
        assert!(add_in_file(&path, spec(dir.path(), " "), now).is_err());
        assert_eq!(list_lines(&[]), "Antrian kosong");
    }

    #[test]
    fn queue_is_capped_at_100_waiting_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(QUEUE_FILE);
        let now = Local::now();
        update_json(&path, |f: &mut QueueFile| {
            for i in 0..MAX_QUEUED {
                add_task(f, spec(dir.path(), &format!("t{i}")), now).unwrap();
            }
        })
        .unwrap();
        assert_eq!(add_in_file(&path, spec(dir.path(), "satu lagi"), now).unwrap_err(), FULL_MESSAGE);
        let first = list_in_file(&path).unwrap()[0].id.clone();
        cancel_in_file(&path, &first, now).unwrap();
        assert!(add_in_file(&path, spec(dir.path(), "satu lagi"), now).is_ok(), "room again");
    }

    #[test]
    fn corrupt_file_is_reported_never_read_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(QUEUE_FILE);
        std::fs::write(&path, b"{nope").unwrap();
        assert_eq!(list_in_file(&path).unwrap_err(), CORRUPT_MESSAGE);
        assert_eq!(add_in_file(&path, spec(dir.path(), "x"), Local::now()).unwrap_err(), CORRUPT_MESSAGE);
        assert_eq!(cancel_in_file(&path, "t1", Local::now()).unwrap_err(), CORRUPT_MESSAGE);
        assert_eq!(std::fs::read(&path).unwrap(), b"{nope", "left for the GUI to recover");
    }
}
