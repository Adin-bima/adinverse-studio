//! Action trail (`jejak.jsonl`) and the daily digest text.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub const AUDIT_FILE: &str = "jejak.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuditLine {
    /// RFC 3339, local time.
    pub at: String,
    pub pane: String,
    pub persona: String,
    pub action: String,
    pub args: Vec<String>,
    pub summary: String,
    /// "auto" | "user"
    pub by: String,
    /// "diizinkan" | "ditolak" | "dijalankan" | "ok" | "gagal" | "dicabut"
    pub result: String,
    pub note: Option<String>,
    pub approval: Option<String>,
}

pub fn append(results_dir: &Path, line: &AuditLine) -> io::Result<()> {
    fs::create_dir_all(results_dir)?;
    let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
    text.push('\n');
    let mut f = OpenOptions::new().create(true).append(true).open(results_dir.join(AUDIT_FILE))?;
    f.write_all(text.as_bytes())
}

/// (auto lines with result "dijalankan" on `day`, lines with result "gagal" on `day`).
/// `day` is `YYYY-MM-DD`; broken lines are skipped.
pub fn day_counts(results_dir: &Path, day: &str) -> io::Result<(usize, usize)> {
    let text = match fs::read_to_string(results_dir.join(AUDIT_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((0, 0)),
        Err(e) => return Err(e),
    };
    let (mut ran, mut failed) = (0, 0);
    for l in text.lines() {
        let Ok(a) = serde_json::from_str::<AuditLine>(l) else { continue };
        if !a.at.starts_with(day) {
            continue;
        }
        if a.by == "auto" && a.result == "dijalankan" {
            ran += 1;
        }
        if a.result == "gagal" {
            failed += 1;
        }
    }
    Ok((ran, failed))
}

/// `(team, ran, failed)` per team; nothing ran gives `None`.
pub fn digest_text(per_team: &[(String, usize, usize)], day: &str) -> Option<(String, String)> {
    if per_team.iter().map(|t| t.1).sum::<usize>() == 0 {
        return None;
    }
    let body = per_team
        .iter()
        .map(|(t, n, g)| format!("{t}: {n} tindakan otomatis, {g} gagal"))
        .collect::<Vec<_>>()
        .join("\n");
    Some((format!("Ringkasan full auto {day}"), body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: &str, by: &str, result: &str) -> AuditLine {
        AuditLine {
            at: at.into(),
            pane: "p1".into(),
            persona: "senior-fe".into(),
            action: "push".into(),
            by: by.into(),
            result: result.into(),
            ..Default::default()
        }
    }

    #[test]
    fn append_and_count() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("sub");
        let d = "2026-11-28";
        append(&dir, &line("2026-11-28T09:00:00+07:00", "auto", "dijalankan")).unwrap();
        append(&dir, &line("2026-11-28T10:00:00+07:00", "auto", "dijalankan")).unwrap();
        append(&dir, &line("2026-11-28T11:00:00+07:00", "user", "dijalankan")).unwrap();
        fs::OpenOptions::new().append(true).open(dir.join(AUDIT_FILE)).unwrap().write_all(b"{rusak\n").unwrap();
        append(&dir, &line("2026-11-27T23:00:00+07:00", "auto", "dijalankan")).unwrap();
        assert_eq!(day_counts(&dir, d).unwrap(), (2, 0));
        append(&dir, &line("2026-11-28T12:00:00+07:00", "auto", "gagal")).unwrap();
        assert_eq!(day_counts(&dir, d).unwrap(), (2, 1));
        assert_eq!(day_counts(&t.path().join("none"), d).unwrap(), (0, 0));
    }

    #[test]
    fn digest_skips_empty() {
        assert_eq!(digest_text(&[("epic-toko".into(), 0, 0)], "2026-11-28"), None);
        assert_eq!(digest_text(&[], "2026-11-28"), None);
        assert_eq!(
            digest_text(&[("epic-toko".into(), 3, 1)], "2026-11-28"),
            Some((
                "Ringkasan full auto 2026-11-28".to_string(),
                "epic-toko: 3 tindakan otomatis, 1 gagal".to_string()
            ))
        );
    }
}
