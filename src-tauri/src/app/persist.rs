use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const STATE_FILE: &str = "state.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Persisted {
    pub open_tabs: Vec<String>,
    pub active: Option<String>,
    pub collapsed: HashMap<String, Vec<String>>,
    pub sidebar_width: u32,
    pub sidebar_open: bool,
}

impl Default for Persisted {
    fn default() -> Self {
        Persisted {
            open_tabs: Vec::new(),
            active: None,
            collapsed: HashMap::new(),
            sidebar_width: 250,
            sidebar_open: true,
        }
    }
}

/// Missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> Persisted {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Writes `<path>.tmp` then renames it over `path`.
pub fn save(path: &Path, p: &Persisted) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let json = serde_json::to_vec_pretty(p).map_err(std::io::Error::other)?;
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, &json)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_roundtrip_and_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join(STATE_FILE);
        assert_eq!(load(&path), Persisted::default());
        let p = Persisted {
            open_tabs: vec!["a".into(), "b".into()],
            active: Some("b".into()),
            collapsed: HashMap::from([("a".into(), vec!["repo1".into()])]),
            sidebar_width: 300,
            sidebar_open: false,
        };
        save(&path, &p).unwrap();
        assert_eq!(load(&path), p);
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::write(&path, "{oops").unwrap();
        assert_eq!(load(&path), Persisted::default());
    }

    #[test]
    fn persisted_is_camel_case_with_defaults() {
        let v = serde_json::to_value(Persisted::default()).unwrap();
        assert_eq!(v["sidebarWidth"], 250);
        assert_eq!(v["sidebarOpen"], true);
        assert!(v.get("openTabs").is_some());
        let p: Persisted = serde_json::from_str(r#"{"openTabs":["x"]}"#).unwrap();
        assert_eq!(p.open_tabs, vec!["x".to_string()]);
        assert_eq!(p.sidebar_width, 250);
        assert!(p.sidebar_open);
    }
}
