pub mod scheduler;
pub mod store;
pub mod when;

use crate::datafile::{read_json, update_json};
use chrono::{DateTime, Local};
use std::io;
use std::path::Path;
use store::{Origin, Reminder, ReminderFile, ReminderState};

pub const REMINDERS_FILE: &str = "reminders.json";

/// Adds a reminder to `path` and returns it (id assigned under the file lock).
pub fn schedule_in_file(
    path: &Path,
    at: DateTime<Local>,
    message: String,
    title: Option<String>,
    origin: Origin,
    now: DateTime<Local>,
) -> io::Result<Reminder> {
    update_json(path, |f: &mut ReminderFile| {
        let r = Reminder {
            id: store::new_id(now, &f.reminders),
            at,
            message,
            title,
            origin,
            created: now,
            state: ReminderState::Active,
            fired: false,
        };
        store::add(f, r.clone());
        r
    })
}

/// Error text for an unknown reminder id; also how the CLI recognises that reply.
pub fn not_found_message(id: &str) -> String {
    format!("Pengingat {id} tidak ditemukan")
}

/// False when no reminder has that id.
pub fn cancel_in_file(path: &Path, id: &str) -> io::Result<bool> {
    update_json(path, |f: &mut ReminderFile| store::cancel(f, id))
}

/// Active reminders, earliest first.
pub fn active_in_file(path: &Path) -> io::Result<Vec<Reminder>> {
    let f: ReminderFile = read_json(path)?;
    Ok(store::active(&f).into_iter().cloned().collect())
}
