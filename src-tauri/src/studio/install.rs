use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use super::personas::{agent_name, is_managed, render_agent_file, AGENT_PREFIX};
use super::settings::TeamSettings;
use crate::mcp::agents::write_atomic;

const MAX_BYTES: u64 = 1024 * 1024;
pub(super) const UNREADABLE: &str = "Konfigurasi tidak bisa dibaca — ubah manual";
const FOREIGN: &str = "milik user, tidak diubah";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileAction {
    Written,
    Removed,
    Unchanged,
    Foreign,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallItem {
    pub dir: String,
    pub file: String,
    pub action: FileAction,
    pub message: Option<String>,
}

pub(super) fn item(dir: &Path, file: &str, action: FileAction, message: Option<String>) -> InstallItem {
    InstallItem { dir: dir.display().to_string(), file: file.to_string(), action, message }
}

pub(super) fn failed(dir: &Path, file: &str, message: &str) -> InstallItem {
    item(dir, file, FileAction::Failed, Some(message.to_string()))
}

/// `Ok(None)` = file absent. Anything that is not a small regular UTF-8 file is an error.
pub(super) fn read_small(path: &Path) -> Result<Option<String>, ()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(());
    }
    std::fs::read_to_string(path).map(Some).map_err(|_| ())
}

fn is_agent_file(name: &str) -> bool {
    name.starts_with(AGENT_PREFIX) && name.ends_with(".md")
}

/// Removes every managed `studio-*.md` not in `keep`; user-owned ones are reported, never touched.
fn sweep(dir: &Path, keep: &BTreeSet<String>, out: &mut Vec<InstallItem>) {
    let agents = dir.join("agents");
    let Ok(rd) = std::fs::read_dir(&agents) else { return };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_agent_file(n) && !keep.contains(n))
        .collect();
    names.sort();
    for name in names {
        let path = agents.join(&name);
        match read_small(&path) {
            Ok(Some(text)) if is_managed(&text) => match std::fs::remove_file(&path) {
                Ok(()) => out.push(item(dir, &name, FileAction::Removed, None)),
                Err(e) => out.push(failed(dir, &name, &format!("Gagal menghapus: {e}"))),
            },
            Ok(Some(_)) => out.push(item(dir, &name, FileAction::Foreign, Some(FOREIGN.into()))),
            Ok(None) => {}
            Err(()) => out.push(failed(dir, &name, UNREADABLE)),
        }
    }
}

pub fn apply_agents(dir: &Path, s: &TeamSettings) -> Vec<InstallItem> {
    if !s.enabled {
        return remove_agents(dir);
    }
    let agents = dir.join("agents");
    let mut out = Vec::new();
    let mut keep = BTreeSet::new();
    for p in s.installed_personas() {
        let file = format!("{}.md", agent_name(p.id));
        keep.insert(file.clone());
        let path = agents.join(&file);
        let want = render_agent_file(p, &s.model_of(p.id));
        match read_small(&path) {
            Err(()) => out.push(failed(dir, &file, UNREADABLE)),
            Ok(Some(cur)) if !is_managed(&cur) => {
                out.push(item(dir, &file, FileAction::Foreign, Some(FOREIGN.into())))
            }
            Ok(Some(cur)) if cur == want => out.push(item(dir, &file, FileAction::Unchanged, None)),
            Ok(_) => match write_atomic(&path, want.as_bytes()) {
                Ok(()) => out.push(item(dir, &file, FileAction::Written, None)),
                Err(e) => out.push(failed(dir, &file, &e)),
            },
        }
    }
    sweep(dir, &keep, &mut out);
    out
}

pub fn remove_agents(dir: &Path) -> Vec<InstallItem> {
    let mut out = Vec::new();
    sweep(dir, &BTreeSet::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn on() -> TeamSettings {
        let mut s = TeamSettings::default_for(None);
        s.enabled = true;
        s
    }

    fn count(v: &[InstallItem], a: FileAction) -> usize {
        v.iter().filter(|i| i.action == a).count()
    }

    fn find<'a>(v: &'a [InstallItem], f: &str) -> &'a InstallItem {
        v.iter().find(|i| i.file == f).unwrap()
    }

    #[test]
    fn writes_installed_personas() {
        let d = tempfile::tempdir().unwrap();
        let r = apply_agents(d.path(), &on());
        assert_eq!(count(&r, FileAction::Written), 11);
        let r = apply_agents(d.path(), &on());
        assert_eq!(count(&r, FileAction::Unchanged), 11);
        assert_eq!(r.len(), 11);
    }

    #[test]
    fn turning_off_removes() {
        let d = tempfile::tempdir().unwrap();
        let mut s = on();
        apply_agents(d.path(), &s);
        s.personas.get_mut("senior-qa").unwrap().enabled = false;
        let r = apply_agents(d.path(), &s);
        assert_eq!(find(&r, "studio-senior-qa.md").action, FileAction::Removed);
        assert_eq!(find(&r, "studio-qa-assistant.md").action, FileAction::Removed);
        assert_eq!(count(&r, FileAction::Removed), 2);
        assert_eq!(count(&r, FileAction::Unchanged), 9);
        assert!(!d.path().join("agents/studio-senior-qa.md").exists());
    }

    #[test]
    fn foreign_studio_file_is_never_touched() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("agents/studio-senior-fe.md");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, "punya user").unwrap();
        let mut s = on();
        let r = apply_agents(d.path(), &s);
        let it = find(&r, "studio-senior-fe.md");
        assert_eq!(it.action, FileAction::Foreign);
        assert_eq!(it.message.as_deref(), Some("milik user, tidak diubah"));
        assert_eq!(fs::read_to_string(&f).unwrap(), "punya user");
        s.personas.get_mut("senior-fe").unwrap().enabled = false;
        let r = apply_agents(d.path(), &s);
        assert_eq!(find(&r, "studio-senior-fe.md").action, FileAction::Foreign);
        assert_eq!(fs::read_to_string(&f).unwrap(), "punya user");
        let r = remove_agents(d.path());
        assert_eq!(find(&r, "studio-senior-fe.md").action, FileAction::Foreign);
        assert_eq!(fs::read_to_string(&f).unwrap(), "punya user");
    }

    #[test]
    fn other_agents_untouched() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("agents");
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join("reviewer.md"), "r").unwrap();
        fs::write(a.join("studio-notes.txt"), "n").unwrap();
        apply_agents(d.path(), &on());
        remove_agents(d.path());
        assert_eq!(fs::read_to_string(a.join("reviewer.md")).unwrap(), "r");
        assert_eq!(fs::read_to_string(a.join("studio-notes.txt")).unwrap(), "n");
    }

    #[test]
    fn stale_managed_file_removed() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("agents/studio-lama.md");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, format!("---\nname: x\n---\n{}\nlama\n", super::super::personas::MANAGED_MARK)).unwrap();
        let r = apply_agents(d.path(), &on());
        assert_eq!(find(&r, "studio-lama.md").action, FileAction::Removed);
        assert!(!f.exists());
    }

    #[test]
    fn feature_off_removes_all_managed() {
        let d = tempfile::tempdir().unwrap();
        apply_agents(d.path(), &on());
        let mut s = on();
        s.enabled = false;
        let r = apply_agents(d.path(), &s);
        assert_eq!(count(&r, FileAction::Removed), 11);
        assert_eq!(fs::read_dir(d.path().join("agents")).unwrap().count(), 0);
    }

    #[test]
    fn oversized_file_fails() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("agents/studio-senior-fe.md");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, vec![b'a'; 1024 * 1024 + 1]).unwrap();
        let r = apply_agents(d.path(), &on());
        let it = find(&r, "studio-senior-fe.md");
        assert_eq!(it.action, FileAction::Failed);
        assert_eq!(it.message.as_deref(), Some("Konfigurasi tidak bisa dibaca — ubah manual"));
    }
}
