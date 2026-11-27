//! Pengaturan tim yang hidup di GUI: dimuat dari `team.json`, disimpan bersama cerminan
//! batas asisten ke `limits.json`.

use super::settings::{self, TeamSettings};
use crate::memory::limits::{LIMITS_FILE, Limits};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct StudioSettings {
    dir: PathBuf,
    total_mb: Option<u64>,
    inner: Mutex<TeamSettings>,
}

impl StudioSettings {
    pub fn new(dir: PathBuf, total_mb: Option<u64>) -> Arc<Self> {
        let loaded = settings::load(&dir, total_mb);
        Arc::new(Self { dir, total_mb, inner: Mutex::new(loaded) })
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn total_mb(&self) -> Option<u64> {
        self.total_mb
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, TeamSettings> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get(&self) -> TeamSettings {
        self.lock().clone()
    }

    /// Menulis `team.json`, lalu mencerminkan batas asisten ke `limits.json`.
    pub fn save(&self, s: TeamSettings) -> Result<(), String> {
        settings::save(&self.dir, &s)?;
        crate::datafile::update_json(&self.dir.join(LIMITS_FILE), |l: &mut Limits| settings::apply_to_limits(&s, l))
            .map_err(|e| format!("Gagal menyimpan {LIMITS_FILE}: {e}"))?;
        *self.lock() = s;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_updates_memory_file_and_limits() {
        let dir = tempfile::tempdir().unwrap();
        let st = StudioSettings::new(dir.path().to_path_buf(), None);
        assert!(!st.get().enabled);
        let mut s = st.get();
        s.enabled = true;
        s.assistant_limits.insert("fe".into(), 3);
        st.save(s.clone()).unwrap();
        assert_eq!(st.get(), s);
        assert_eq!(settings::load(dir.path(), None), s);
        let l = Limits::load(dir.path());
        assert_eq!(l.gate_slots["assistant:fe"], 3);
        assert!(st.save(TeamSettings { team_limit: 9, ..s.clone() }).is_err());
        assert_eq!(st.get(), s);
    }
}
