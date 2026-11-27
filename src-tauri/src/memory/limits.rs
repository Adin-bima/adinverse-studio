//! Tunable thresholds, stored in `limits.json` next to the other app data files.

use crate::datafile::read_json;
use serde::{Deserialize, Serialize};
use crate::gate::GateName;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

pub const LIMITS_FILE: &str = "limits.json";

/// Slots for a gate that has no entry in `gate_slots`.
pub const DEFAULT_GATE_SLOTS: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Limits {
    pub version: u32,
    /// Available memory at or above this is level OK.
    pub ok_mb: u64,
    pub tight_mb: u64,
    pub low_mb: u64,
    pub heavy_slots: u8,
    pub browser_slots: u8,
    /// Slots per project or assistant gate; `heavy` and `browser` have their own fields.
    pub gate_slots: BTreeMap<String, u8>,
    /// A heavy job with `--expect` needs `expect + heavy_margin_mb` available.
    pub heavy_margin_mb: u64,
    pub queue_max_active: u8,
    pub queue_min_avail_mb: u64,
    pub queue_gap_s: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            version: crate::datafile::FILE_VERSION,
            ok_mb: 8192,
            tight_mb: 6144,
            low_mb: 4096,
            heavy_slots: 2,
            browser_slots: 4,
            gate_slots: BTreeMap::new(),
            heavy_margin_mb: 4096,
            queue_max_active: 2,
            queue_min_avail_mb: 6144,
            queue_gap_s: 120,
        }
    }
}

impl Limits {
    pub fn slots_for(&self, g: &GateName) -> u8 {
        match g.as_str() {
            "heavy" => self.heavy_slots,
            "browser" => self.browser_slots,
            k => self.gate_slots.get(k).copied().unwrap_or(DEFAULT_GATE_SLOTS),
        }
    }

    /// Bounds a user may set. `total_mb` (physical RAM, when known) caps every MB value.
    pub fn validate(&self, total_mb: Option<u64>) -> Result<(), String> {
        if !(1..=8).contains(&self.heavy_slots) {
            return Err("Slot heavy harus 1 sampai 8".into());
        }
        if !(1..=8).contains(&self.browser_slots) {
            return Err("Slot browser harus 1 sampai 8".into());
        }
        for (k, v) in &self.gate_slots {
            if k == "heavy" || k == "browser" || GateName::parse(k).is_err() {
                return Err(format!("Gate {k} tidak valid di gateSlots"));
            }
            let max = if k == crate::studio::settings::TOTAL_GATE { 40 } else { 10 };
            if *v > max {
                return Err(format!("Slot gate {k} harus 0 sampai {max}"));
            }
        }
        if !(1..=16).contains(&self.queue_max_active) {
            return Err("Maks task aktif harus 1 sampai 16".into());
        }
        if !(self.low_mb < self.tight_mb && self.tight_mb < self.ok_mb) {
            return Err("Batas memori harus berurutan: kritis < ketat < OK".into());
        }
        if self.heavy_margin_mb < 512 {
            return Err("Margin heavy minimal 0,5 GB".into());
        }
        if self.queue_min_avail_mb < 1024 {
            return Err("Min RAM tersedia minimal 1 GB".into());
        }
        if self.queue_gap_s > 3600 {
            return Err("Jarak peluncuran maksimal 3600 detik".into());
        }
        if let Some(t) = total_mb {
            let biggest = [self.ok_mb, self.tight_mb, self.low_mb, self.heavy_margin_mb, self.queue_min_avail_mb]
                .into_iter()
                .max()
                .unwrap_or(0);
            if biggest > t {
                return Err("Nilai memori tidak boleh melebihi RAM fisik".into());
            }
        }
        Ok(())
    }

    /// Missing, corrupt or out-of-bounds file gives the defaults; the file itself is left alone.
    pub fn load(dir: &Path) -> Limits {
        match read_json::<Limits>(&dir.join(LIMITS_FILE)) {
            Ok(l) => match l.validate(None) {
                Ok(()) => l,
                Err(e) => {
                    eprintln!("{LIMITS_FILE}: {e}; memakai bawaan");
                    Limits::default()
                }
            },
            Err(e) if e.kind() == io::ErrorKind::InvalidData => Limits::default(),
            Err(e) => {
                eprintln!("limits: {e}");
                Limits::default()
            }
        }
    }
}

/// Re-reads `limits.json` only when its modification time or size changed.
#[derive(Default)]
pub struct LimitsCache {
    stamp: Option<(std::time::SystemTime, u64)>,
    loaded: bool,
    limits: Limits,
}

impl LimitsCache {
    pub fn get(&mut self, dir: &Path) -> Limits {
        let stamp = std::fs::metadata(dir.join(LIMITS_FILE))
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if !self.loaded || stamp != self.stamp {
            self.limits = Limits::load(dir);
            self.stamp = stamp;
            self.loaded = true;
        }
        self.limits.clone()
    }
}

impl LimitsCache {
    /// The cached limits without touching the disk (loads once if never loaded).
    pub fn cached(&mut self, dir: &Path) -> Limits {
        if !self.loaded {
            return self.get(dir);
        }
        self.limits.clone()
    }
}

/// One `limits.json` cache for the whole GUI: the sampler refreshes it once per sample (one
/// `stat`), the gate reads the result without I/O.
pub struct SharedLimits {
    dir: std::path::PathBuf,
    cache: std::sync::Mutex<LimitsCache>,
}

impl SharedLimits {
    pub fn new(dir: &Path) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self { dir: dir.to_path_buf(), cache: Default::default() })
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, LimitsCache> {
        self.cache.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Re-reads `limits.json` if it changed.
    pub fn refresh(&self) -> Limits {
        self.cache().get(&self.dir)
    }

    /// The limits as of the last refresh.
    pub fn current(&self) -> Limits {
        self.cache().cached(&self.dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_file_partial_uses_defaults() {
        let l: Limits = serde_json::from_str(r#"{"queueMaxActive":3}"#).unwrap();
        assert_eq!(l.queue_max_active, 3);
        assert_eq!(Limits { queue_max_active: 2, ..l }, Limits::default());
    }

    #[test]
    fn limits_file_has_a_version_and_ignores_unknown_fields() {
        assert_eq!(serde_json::to_value(Limits::default()).unwrap()["version"], 1);
        let l: Limits = serde_json::from_str(r#"{"version":3,"okMb":9000,"newKnob":true}"#).unwrap();
        assert_eq!(l.ok_mb, 9000);
    }

    #[test]
    fn cache_reloads_only_on_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = LimitsCache::default();
        assert_eq!(c.get(dir.path()), Limits::default());
        let f = dir.path().join(LIMITS_FILE);
        std::fs::write(&f, br#"{"okMb":10000}"#).unwrap();
        assert_eq!(c.get(dir.path()).ok_mb, 10000);
        // Same stamp: a rewrite with identical size and mtime is not re-read.
        std::fs::write(&f, br#"{"okMb":20000}"#).unwrap();
        let m = std::fs::metadata(&f).unwrap().modified().unwrap();
        c.stamp = Some((m, std::fs::metadata(&f).unwrap().len()));
        assert_eq!(c.get(dir.path()).ok_mb, 10000);
        std::fs::write(&f, br#"{"okMb":9500}"#).unwrap();
        assert_eq!(c.get(dir.path()).ok_mb, 9500);
    }

    #[test]
    fn shared_cache_reads_disk_only_on_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let s = SharedLimits::new(dir.path());
        assert_eq!(s.current(), Limits::default());
        std::fs::write(dir.path().join(LIMITS_FILE), br#"{"okMb":12000}"#).unwrap();
        assert_eq!(s.current().ok_mb, 8192, "no I/O without refresh");
        assert_eq!(s.refresh().ok_mb, 12000);
        assert_eq!(s.current().ok_mb, 12000);
    }

    #[test]
    fn load_missing_and_corrupt_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Limits::load(dir.path()), Limits::default());
        std::fs::write(dir.path().join(LIMITS_FILE), b"{nope").unwrap();
        assert_eq!(Limits::load(dir.path()), Limits::default());
        std::fs::write(dir.path().join(LIMITS_FILE), br#"{"okMb":10000}"#).unwrap();
        assert_eq!(Limits::load(dir.path()).ok_mb, 10000);
    }

    #[test]
    fn validate_bounds() {
        let d = Limits::default();
        assert!(d.validate(Some(16384)).is_ok());
        assert!(Limits { heavy_slots: 0, ..d.clone() }.validate(None).is_err());
        assert!(Limits { heavy_slots: 9, ..d.clone() }.validate(None).is_err());
        assert!(Limits { queue_max_active: 17, ..d.clone() }.validate(None).is_err());
        assert!(Limits { tight_mb: 9000, ..d.clone() }.validate(None).is_err());
        assert!(Limits { heavy_margin_mb: 100, ..d.clone() }.validate(None).is_err());
        assert!(Limits { queue_min_avail_mb: 100, ..d.clone() }.validate(None).is_err());
        assert!(Limits { queue_gap_s: 3601, ..d.clone() }.validate(None).is_err());
        assert!(d.validate(Some(4000)).is_err());
    }

    #[test]
    fn load_invalid_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(LIMITS_FILE), br#"{"heavySlots":0}"#).unwrap();
        assert_eq!(Limits::load(dir.path()), Limits::default());
    }

    #[test]
    fn old_file_gets_gate_defaults() {
        let l: Limits = serde_json::from_str(r#"{"version":1,"okMb":9000,"heavySlots":3}"#).unwrap();
        assert_eq!(l.browser_slots, 4);
        assert!(l.gate_slots.is_empty());
        assert_eq!(l.ok_mb, 9000);
        assert_eq!(l.heavy_slots, 3);
    }

    #[test]
    fn slots_for_each_gate() {
        use crate::gate::GateName;
        let d = Limits::default();
        let g = |s: &str| GateName::parse(s).unwrap();
        assert_eq!(d.slots_for(&GateName::heavy()), 2);
        assert_eq!(d.slots_for(&GateName::browser()), 4);
        assert_eq!(d.slots_for(&g("docker")), 1);
        assert_eq!(d.slots_for(&g("assistant:fe")), 1);
        let l = Limits {
            gate_slots: [("assistant:fe".to_string(), 10), ("docker".to_string(), 0)].into(),
            ..d
        };
        assert_eq!(l.slots_for(&g("assistant:fe")), 10);
        assert_eq!(l.slots_for(&g("docker")), 0);
    }

    #[test]
    fn gate_slot_bounds() {
        let d = Limits::default();
        let with = |k: &str, v: u8| Limits { gate_slots: [(k.to_string(), v)].into(), ..d.clone() };
        assert!(Limits { browser_slots: 0, ..d.clone() }.validate(None).is_err());
        assert!(Limits { browser_slots: 9, ..d.clone() }.validate(None).is_err());
        assert!(with("docker", 11).validate(None).is_err());
        assert!(with("heavy", 1).validate(None).is_err());
        assert!(with("browser", 1).validate(None).is_err());
        assert!(with("Bad", 1).validate(None).is_err());
        assert!(with("docker", 0).validate(None).is_ok());
        assert!(with("assistant:total", 40).validate(None).is_ok());
        assert!(with("assistant:total", 41).validate(None).is_err());
    }

    #[test]
    fn load_accepts_assistant_total_12() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(LIMITS_FILE),
            br#"{"gateSlots":{"assistant:total":12}}"#,
        )
        .unwrap();
        assert_eq!(Limits::load(dir.path()).gate_slots["assistant:total"], 12);
    }
}
