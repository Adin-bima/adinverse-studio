//! Team settings (`team.json`): which personas are installed, their models, assistant limits.

use crate::datafile::{FILE_VERSION, read_json, update_json};
use crate::memory::limits::Limits;
use crate::studio::personas::{ASSISTANT_FIELDS, MODELS, PERSONAS, PersonaDef, Role, persona};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const TEAM_FILE: &str = "team.json";
pub const TOTAL_GATE: &str = "assistant:total";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonaSetting {
    pub enabled: bool,
    /// Empty means the persona's default model.
    pub model: String,
}

impl Default for PersonaSetting {
    fn default() -> Self {
        Self { enabled: true, model: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigDirSetting {
    pub path: String,
    pub selected: bool,
}

/// How a field's assistants run: their own pane, or a subagent inside the senior's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantMode {
    #[default]
    Pane,
    Subagent,
}

impl AssistantMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pane => "pane",
            Self::Subagent => "subagent",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamSettings {
    pub version: u32,
    pub enabled: bool,
    pub personas: BTreeMap<String, PersonaSetting>,
    pub assistant_limits: BTreeMap<String, u8>,
    /// Sparse: a field not listed runs as a pane.
    pub assistant_modes: BTreeMap<String, AssistantMode>,
    pub total_assistants: u8,
    pub team_limit: u8,
    pub manual_seniors: bool,
    pub config_dirs: Vec<ConfigDirSetting>,
    /// Keyed by main checkout path.
    pub project_files: BTreeMap<String, String>,
    /// Keyed by main checkout path.
    pub project_config_dirs: BTreeMap<String, String>,
    /// Targets allowed without a click in full auto. Keyed by main checkout path (`repo_key`).
    pub auto_allow: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Ringan,
    Sedang,
    Kuat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetValues {
    pub team_limit: u8,
    pub assistant_limits: BTreeMap<String, u8>,
    pub total_assistants: u8,
    pub heavy_slots: u8,
    pub browser_slots: u8,
    pub manual_seniors: bool,
}

/// Physical RAM in GB, rounded up to a multiple of 4.
pub fn nominal_gb(total_mb: u64) -> u64 {
    total_mb.div_ceil(1024).div_ceil(4) * 4
}

pub fn preset_for_ram(total_mb: u64) -> Preset {
    match nominal_gb(total_mb) {
        0..=16 => Preset::Ringan,
        17..=31 => Preset::Sedang,
        _ => Preset::Kuat,
    }
}

pub fn preset_values(p: Preset) -> PresetValues {
    let (team_limit, [fe, qa, be, product], total_assistants, heavy_slots, browser_slots, manual_seniors) = match p {
        Preset::Ringan => (1, [2, 2, 1, 1], 2, 1, 1, true),
        Preset::Sedang => (2, [5, 5, 3, 2], 6, 2, 2, false),
        Preset::Kuat => (3, [10, 10, 5, 2], 12, 2, 4, false),
    };
    PresetValues {
        team_limit,
        assistant_limits: [("fe", fe), ("qa", qa), ("be", be), ("product", product)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        total_assistants,
        heavy_slots,
        browser_slots,
        manual_seniors,
    }
}

impl TeamSettings {
    /// Off by default; every persona on with its default model; numbers from the RAM preset
    /// (unknown RAM gives Sedang).
    pub fn default_for(total_mb: Option<u64>) -> Self {
        let v = preset_values(total_mb.map_or(Preset::Sedang, preset_for_ram));
        Self {
            version: FILE_VERSION,
            enabled: false,
            personas: PERSONAS
                .iter()
                .map(|p| {
                    (p.id.to_string(), PersonaSetting { enabled: true, model: p.default_model.to_string() })
                })
                .collect(),
            assistant_limits: v.assistant_limits,
            total_assistants: v.total_assistants,
            team_limit: v.team_limit,
            manual_seniors: v.manual_seniors,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        for (f, v) in &self.assistant_limits {
            if !ASSISTANT_FIELDS.contains(&f.as_str()) {
                return Err(format!("Bidang {f} tidak dikenal"));
            }
            if *v > 10 {
                return Err(format!("Batas asisten {f} harus 0 sampai 10"));
            }
        }
        for f in self.assistant_modes.keys() {
            if !ASSISTANT_FIELDS.contains(&f.as_str()) {
                return Err(format!("Bidang {f} tidak dikenal"));
            }
        }
        if self.total_assistants > 40 {
            return Err("Total asisten harus 0 sampai 40".into());
        }
        if !(1..=5).contains(&self.team_limit) {
            return Err("Batas tim harus 1 sampai 5".into());
        }
        for (id, s) in &self.personas {
            if persona(id).is_none() {
                return Err(format!("Persona {id} tidak dikenal"));
            }
            if !s.model.is_empty() && !MODELS.contains(&s.model.as_str()) {
                return Err(format!("Model {} tidak dikenal", s.model));
            }
        }
        for targets in self.auto_allow.values() {
            for t in targets {
                if !crate::studio::project::is_name(t, 32, &['-']) {
                    return Err(format!("Target {t} tidak valid"));
                }
            }
        }
        Ok(())
    }

    pub fn persona_on(&self, id: &str) -> bool {
        self.personas.get(id).is_none_or(|s| s.enabled)
    }

    pub fn model_of(&self, id: &str) -> String {
        match self.personas.get(id) {
            Some(s) if !s.model.is_empty() => s.model.clone(),
            _ => persona(id).map(|p| p.default_model.to_string()).unwrap_or_default(),
        }
    }

    /// The designer has no assistants, so its limit is always 0.
    pub fn assistant_limit(&self, field: &str) -> u8 {
        if field == "designer" {
            return 0;
        }
        self.assistant_limits.get(field).copied().unwrap_or(0)
    }

    /// A field not in the map, the designer and unknown fields run as a pane.
    pub fn assistant_mode(&self, field: &str) -> AssistantMode {
        self.assistant_modes.get(field).copied().unwrap_or_default()
    }

    pub fn installed_personas(&self) -> Vec<&'static PersonaDef> {
        PERSONAS
            .iter()
            .filter(|p| {
                if !self.persona_on(p.id) {
                    return false;
                }
                match p.role {
                    Role::Orchestrator | Role::Senior => true,
                    Role::Assistant => {
                        p.senior.is_some_and(|s| self.persona_on(s))
                            && p.field.is_some_and(|f| self.assistant_limit(f) > 0)
                    }
                }
            })
            .collect()
    }
}

/// Missing, corrupt or out-of-bounds file gives `default_for`; the file is left alone.
pub fn load(dir: &Path, total_mb: Option<u64>) -> TeamSettings {
    let path = dir.join(TEAM_FILE);
    if !path.exists() {
        return TeamSettings::default_for(total_mb);
    }
    match read_json::<TeamSettings>(&path) {
        Ok(s) => match s.validate() {
            Ok(()) => s,
            Err(e) => {
                eprintln!("{TEAM_FILE}: {e}; memakai bawaan");
                TeamSettings::default_for(total_mb)
            }
        },
        Err(e) => {
            eprintln!("{TEAM_FILE}: {e}; memakai bawaan");
            TeamSettings::default_for(total_mb)
        }
    }
}

pub fn save(dir: &Path, s: &TeamSettings) -> Result<(), String> {
    s.validate()?;
    update_json(&dir.join(TEAM_FILE), |v: &mut TeamSettings| *v = s.clone())
        .map_err(|e| format!("Gagal menyimpan {TEAM_FILE}: {e}"))
}

/// Mirrors the assistant limits into the gate slots; other gate keys are not touched.
pub fn apply_to_limits(s: &TeamSettings, l: &mut Limits) {
    for f in ASSISTANT_FIELDS {
        l.gate_slots.insert(format!("assistant:{f}"), s.assistant_limit(f));
    }
    l.gate_slots.insert(TOTAL_GATE.to_string(), s.total_assistants);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kuat() -> TeamSettings {
        let v = preset_values(Preset::Kuat);
        TeamSettings {
            assistant_limits: v.assistant_limits,
            total_assistants: v.total_assistants,
            ..TeamSettings::default_for(None)
        }
    }

    #[test]
    fn nominal_ram_rounds_up() {
        assert_eq!(nominal_gb(15_667), 16);
        assert_eq!(preset_for_ram(15_667), Preset::Ringan);
        assert_eq!(nominal_gb(31_846), 32);
        assert_eq!(preset_for_ram(31_846), Preset::Kuat);
        assert_eq!(nominal_gb(23_900), 24);
        assert_eq!(preset_for_ram(23_900), Preset::Sedang);
        assert_eq!(nominal_gb(16_384), 16);
        assert_eq!(preset_for_ram(16_384), Preset::Ringan);
        assert_eq!(nominal_gb(17_500), 20);
        assert_eq!(preset_for_ram(17_500), Preset::Sedang);
        assert_eq!(nominal_gb(27_000), 28);
        assert_eq!(preset_for_ram(27_000), Preset::Sedang);
        assert_eq!(preset_for_ram(32_768), Preset::Kuat);
    }

    #[test]
    fn preset_table() {
        let lim = |a: [u8; 4]| -> BTreeMap<String, u8> {
            ["fe", "qa", "be", "product"].iter().zip(a).map(|(k, v)| (k.to_string(), v)).collect()
        };
        let mk = |t, a, tot, h, b, m| PresetValues {
            team_limit: t,
            assistant_limits: lim(a),
            total_assistants: tot,
            heavy_slots: h,
            browser_slots: b,
            manual_seniors: m,
        };
        assert_eq!(preset_values(Preset::Ringan), mk(1, [2, 2, 1, 1], 2, 1, 1, true));
        assert_eq!(preset_values(Preset::Sedang), mk(2, [5, 5, 3, 2], 6, 2, 2, false));
        assert_eq!(preset_values(Preset::Kuat), mk(3, [10, 10, 5, 2], 12, 2, 4, false));
    }

    #[test]
    fn default_is_off_and_follows_ram() {
        let s = TeamSettings::default_for(Some(15_667));
        assert!(!s.enabled);
        assert_eq!(s.team_limit, 1);
        assert!(s.manual_seniors);
        assert_eq!(s.personas.len(), 11);
        assert!(s.personas.values().all(|p| p.enabled));
        assert_eq!(TeamSettings::default_for(None).team_limit, 2);
        assert!(s.validate().is_ok());
    }

    #[test]
    fn bounds() {
        let base = TeamSettings::default_for(None);
        let err = |s: TeamSettings| s.validate().unwrap_err();
        let mut s = base.clone();
        s.assistant_limits.insert("fe".into(), 11);
        assert_eq!(err(s), "Batas asisten fe harus 0 sampai 10");
        assert_eq!(err(TeamSettings { total_assistants: 41, ..base.clone() }), "Total asisten harus 0 sampai 40");
        assert_eq!(err(TeamSettings { team_limit: 0, ..base.clone() }), "Batas tim harus 1 sampai 5");
        assert_eq!(err(TeamSettings { team_limit: 6, ..base.clone() }), "Batas tim harus 1 sampai 5");
        let mut s = base.clone();
        s.personas.insert("senior-fe".into(), PersonaSetting { enabled: true, model: "gpt".into() });
        assert_eq!(err(s), "Model gpt tidak dikenal");
        let mut s = base.clone();
        s.personas.insert("x".into(), PersonaSetting::default());
        assert_eq!(err(s), "Persona x tidak dikenal");
        let mut s = base;
        s.assistant_limits.insert("total".into(), 1);
        assert_eq!(err(s), "Bidang total tidak dikenal");
    }

    #[test]
    fn installed_follows_toggles() {
        let ids = |s: &TeamSettings| -> Vec<&'static str> { s.installed_personas().iter().map(|p| p.id).collect() };
        let mut s = kuat();
        assert_eq!(ids(&s).len(), 11);
        s.personas.get_mut("senior-qa").unwrap().enabled = false;
        assert!(!ids(&s).contains(&"qa-assistant"));
        assert!(!ids(&s).contains(&"senior-qa"));
        s.assistant_limits.insert("be".into(), 0);
        assert!(!ids(&s).contains(&"be-assistant"));
        s.personas.insert("senior-designer".into(), PersonaSetting::default());
        assert!(ids(&s).contains(&"senior-designer"));
        assert_eq!(s.assistant_limit("designer"), 0);
    }

    #[test]
    fn apply_to_limits_writes_assistant_gates() {
        let mut l = Limits::default();
        l.gate_slots.insert("docker".into(), 1);
        apply_to_limits(&kuat(), &mut l);
        let want: BTreeMap<String, u8> = [
            ("assistant:fe", 10),
            ("assistant:qa", 10),
            ("assistant:be", 5),
            ("assistant:product", 2),
            ("assistant:total", 12),
            ("docker", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(l.gate_slots, want);
        assert!(l.validate(None).is_ok());
    }

    #[test]
    fn roundtrip_and_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path(), None), TeamSettings::default_for(None));
        let s = kuat();
        save(dir.path(), &s).unwrap();
        assert_eq!(load(dir.path(), Some(15_667)), s);
        assert!(save(dir.path(), &TeamSettings { team_limit: 9, ..s }).is_err());
        std::fs::write(dir.path().join(TEAM_FILE), b"{nope").unwrap();
        assert_eq!(load(dir.path(), Some(15_667)), TeamSettings::default_for(Some(15_667)));
    }

    #[test]
    fn auto_allow_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = kuat();
        s.auto_allow.insert("/r".into(), vec!["push".into()]);
        save(dir.path(), &s).unwrap();
        assert_eq!(load(dir.path(), Some(15_667)), s);
        s.auto_allow.insert("/r".into(), vec!["Push!".into()]);
        assert_eq!(save(dir.path(), &s).unwrap_err(), "Target Push! tidak valid");
        let mut v: serde_json::Value = serde_json::to_value(kuat()).unwrap();
        v.as_object_mut().unwrap().remove("autoAllow");
        std::fs::write(dir.path().join(TEAM_FILE), v.to_string()).unwrap();
        assert!(load(dir.path(), Some(15_667)).auto_allow.is_empty());
    }

    #[test]
    fn assistant_mode_default_and_validate() {
        let s = TeamSettings::default_for(None);
        assert_eq!(s.assistant_mode("fe"), AssistantMode::Pane);
        let mut s = TeamSettings::default_for(None);
        s.assistant_modes.insert("fe".into(), AssistantMode::Subagent);
        assert_eq!(s.assistant_mode("fe"), AssistantMode::Subagent);
        assert_eq!(s.assistant_mode("qa"), AssistantMode::Pane);
        assert_eq!(s.assistant_mode("designer"), AssistantMode::Pane);
        assert!(s.validate().is_ok());
        for k in ["designer", "x"] {
            let mut s = TeamSettings::default_for(None);
            s.assistant_modes.insert(k.into(), AssistantMode::Subagent);
            assert_eq!(s.validate().unwrap_err(), format!("Bidang {k} tidak dikenal"));
        }
    }

    #[test]
    fn assistant_modes_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = kuat();
        s.assistant_modes.insert("fe".into(), AssistantMode::Subagent);
        save(dir.path(), &s).unwrap();
        assert_eq!(load(dir.path(), Some(15_667)), s);
        let text = std::fs::read_to_string(dir.path().join(TEAM_FILE)).unwrap();
        assert!(text.replace(' ', "").replace('\n', "").contains("\"assistantModes\":{\"fe\":\"subagent\"}"), "{text}");
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["assistantModes"] = serde_json::json!({"fe": "robot"});
        std::fs::write(dir.path().join(TEAM_FILE), v.to_string()).unwrap();
        assert_eq!(load(dir.path(), Some(15_667)), TeamSettings::default_for(Some(15_667)));
    }
}
