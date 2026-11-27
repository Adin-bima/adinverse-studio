use std::path::{Path, PathBuf};

use serde::Serialize;

use super::settings::ConfigDirSetting;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DirSource {
    Default,
    Env,
    Found,
    Saved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigDir {
    pub path: String,
    pub label: String,
    pub exists: bool,
    pub source: DirSource,
    pub selected: bool,
}

fn norm(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn label(home: &Path, p: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

pub fn is_default_dir(home: &Path, dir: &Path) -> bool {
    norm(dir) == norm(&home.join(".claude"))
}

pub fn detect_config_dirs(home: &Path, env_dirs: &[PathBuf], saved: &[ConfigDirSetting]) -> Vec<ConfigDir> {
    let mut cands: Vec<(PathBuf, DirSource)> = vec![(home.join(".claude"), DirSource::Default)];
    cands.extend(env_dirs.iter().map(|p| (p.clone(), DirSource::Env)));
    let mut found: Vec<PathBuf> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with(".claude-") && p.is_dir() && (p.join("settings.json").is_file() || p.join("projects").is_dir())
        })
        .collect();
    found.sort();
    cands.extend(found.into_iter().map(|p| (p, DirSource::Found)));
    cands.extend(saved.iter().map(|s| (PathBuf::from(&s.path), DirSource::Saved)));

    let mut seen: Vec<PathBuf> = Vec::new();
    let mut out = Vec::new();
    for (p, source) in cands {
        let key = norm(&p);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let selected = match saved.iter().find(|s| norm(Path::new(&s.path)) == norm(&p)) {
            Some(s) => s.selected,
            None => source == DirSource::Default,
        };
        out.push(ConfigDir {
            label: label(home, &p),
            exists: p.exists(),
            path: p.display().to_string(),
            source,
            selected,
        });
    }
    out
}

pub fn env_config_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |v: std::ffi::OsString| {
        if !v.is_empty() {
            let p = PathBuf::from(v);
            if !out.contains(&p) {
                out.push(p);
            }
        }
    };
    if let Some(v) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        add(v);
    }
    for (k, v) in crate::mcp::agents::login_env() {
        if k == "CLAUDE_CONFIG_DIR" {
            add(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn home() -> tempfile::TempDir {
        let h = tempfile::tempdir().unwrap();
        fs::create_dir(h.path().join(".claude")).unwrap();
        fs::create_dir(h.path().join(".claude-kerja")).unwrap();
        fs::write(h.path().join(".claude-kerja/settings.json"), "{}").unwrap();
        fs::create_dir(h.path().join(".claude-kosong")).unwrap();
        h
    }

    #[test]
    fn detects_default_env_found_saved() {
        let h = home();
        let p = h.path();
        let saved = [ConfigDirSetting { path: "/y/cfg".into(), selected: false }];
        let got = detect_config_dirs(p, &[PathBuf::from("/x/cfg")], &saved);
        let paths: Vec<String> = got.iter().map(|d| d.path.clone()).collect();
        let want = [
            p.join(".claude").display().to_string(),
            "/x/cfg".to_string(),
            p.join(".claude-kerja").display().to_string(),
            "/y/cfg".to_string(),
        ];
        assert_eq!(paths, want);
        assert_eq!(got[0].label, "~/.claude");
        assert!(got[0].selected && got[0].exists);
        assert_eq!(got[0].source, DirSource::Default);
        assert!(!got[1].selected && !got[1].exists);
        assert_eq!(got[2].source, DirSource::Found);
        assert!(!got[3].selected);
        assert_eq!(got[3].source, DirSource::Saved);
    }

    #[test]
    fn dedupes_same_dir() {
        let h = home();
        let kerja = h.path().join(".claude-kerja");
        let got = detect_config_dirs(h.path(), &[kerja], &[]);
        let n = got.iter().filter(|d| d.label == "~/.claude-kerja").count();
        assert_eq!(n, 1);
        let d = got.iter().find(|d| d.label == "~/.claude-kerja").unwrap();
        assert_eq!(d.source, DirSource::Env);
    }

    #[test]
    fn missing_default_dir_still_listed() {
        let h = tempfile::tempdir().unwrap();
        let got = detect_config_dirs(h.path(), &[], &[]);
        assert_eq!(got.len(), 1);
        assert!(!got[0].exists);
        assert_eq!(got[0].source, DirSource::Default);
        assert!(is_default_dir(h.path(), &h.path().join(".claude")));
    }
}
