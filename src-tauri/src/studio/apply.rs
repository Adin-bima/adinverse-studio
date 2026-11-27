use std::path::Path;

use serde::Serialize;

use super::config_dirs::ConfigDir;
use super::hook_install::apply_hook;
use super::install::{apply_agents, failed, item, remove_agents, FileAction, InstallItem};
use super::settings::TeamSettings;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub items: Vec<InstallItem>,
}

/// Installs personas, hook and MCP entry in the selected config dirs and cleans the rest.
/// MCP entries are never removed: they may be used outside the team.
pub fn apply_all(
    home: &Path,
    cli: &Path,
    s: &TeamSettings,
    dirs: &[ConfigDir],
    mcp: &dyn Fn(&Path, bool) -> Result<(), String>,
) -> InstallReport {
    let _ = home;
    let mut items = Vec::new();
    for d in dirs {
        let dir = Path::new(&d.path);
        let on = s.enabled && d.selected;
        if !on {
            if d.exists {
                items.extend(remove_agents(dir));
                items.push(apply_hook(dir, cli, false));
            }
            continue;
        }
        if let Err(e) = std::fs::create_dir_all(dir) {
            items.push(failed(dir, "agents", &format!("Folder tidak bisa dibuat: {e}")));
            continue;
        }
        items.extend(apply_agents(dir, s));
        items.push(apply_hook(dir, cli, true));
        items.push(match mcp(dir, true) {
            Ok(()) => item(dir, "mcp", FileAction::Written, None),
            Err(e) => failed(dir, "mcp", &e),
        });
    }
    InstallReport { items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::config_dirs::DirSource;
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;

    fn cd(p: &Path, selected: bool) -> ConfigDir {
        ConfigDir { path: p.display().to_string(), label: String::new(), exists: p.exists(), source: DirSource::Found, selected }
    }

    fn on() -> TeamSettings {
        let mut s = TeamSettings::default_for(None);
        s.enabled = true;
        s
    }

    fn cli() -> PathBuf {
        PathBuf::from("/usr/bin/adinverse-studio-cli")
    }

    #[test]
    fn selected_and_unselected_dirs() {
        let t = tempfile::tempdir().unwrap();
        let (d1, d2) = (t.path().join("a"), t.path().join("b"));
        fs::create_dir_all(&d1).unwrap();
        fs::create_dir_all(&d2).unwrap();
        let s = on();
        // d2 starts installed, then is deselected.
        apply_agents(&d2, &s);
        apply_hook(&d2, &cli(), true);
        assert!(fs::read_dir(d2.join("agents")).unwrap().count() > 0);
        let calls = RefCell::new(Vec::new());
        let mcp = |d: &Path, i: bool| {
            calls.borrow_mut().push((d.to_path_buf(), i));
            Ok(())
        };
        let r = apply_all(t.path(), &cli(), &s, &[cd(&d1, true), cd(&d2, false)], &mcp);
        assert!(fs::read_dir(d1.join("agents")).unwrap().count() > 0);
        assert!(fs::read_to_string(d1.join("settings.json")).unwrap().contains("hook"));
        assert!(r.items.iter().any(|i| i.file == "mcp" && i.action == FileAction::Written));
        assert_eq!(fs::read_dir(d2.join("agents")).unwrap().count(), 0);
        assert!(!fs::read_to_string(d2.join("settings.json")).unwrap().contains("adinverse-studio-cli"));
        assert_eq!(*calls.borrow(), vec![(d1.clone(), true)]);
    }

    #[test]
    fn feature_off_cleans_everything() {
        let t = tempfile::tempdir().unwrap();
        let d1 = t.path().join("a");
        fs::create_dir_all(&d1).unwrap();
        apply_agents(&d1, &on());
        apply_hook(&d1, &cli(), true);
        let mut s = on();
        s.enabled = false;
        let calls = RefCell::new(0);
        let mcp = |_: &Path, _: bool| {
            *calls.borrow_mut() += 1;
            Ok(())
        };
        apply_all(t.path(), &cli(), &s, &[cd(&d1, true)], &mcp);
        assert_eq!(fs::read_dir(d1.join("agents")).unwrap().count(), 0);
        assert_eq!(*calls.borrow(), 0);
    }

    #[test]
    fn selected_missing_dir_is_created_and_unselected_missing_skipped() {
        let t = tempfile::tempdir().unwrap();
        let (m1, m2) = (t.path().join("new"), t.path().join("none"));
        let mcp = |_: &Path, _: bool| Ok(());
        apply_all(t.path(), &cli(), &on(), &[cd(&m1, true), cd(&m2, false)], &mcp);
        assert!(m1.join("agents").exists());
        assert!(!m2.exists());
    }
}
