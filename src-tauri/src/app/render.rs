//! Linux WebKitGTK rendering compatibility: a persisted "render mode" turned into
//! environment variables before Tauri (and so WebKit) starts.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    Default,
    NoDmabuf,
    Cpu,
    NoCompositing,
}

impl RenderMode {
    pub const ALL: [RenderMode; 4] =
        [RenderMode::Default, RenderMode::NoDmabuf, RenderMode::Cpu, RenderMode::NoCompositing];

    /// Lenient: anything unknown is `Default`.
    pub fn parse(s: &str) -> RenderMode {
        match s {
            "no-dmabuf" => RenderMode::NoDmabuf,
            "cpu" => RenderMode::Cpu,
            "no-compositing" => RenderMode::NoCompositing,
            _ => RenderMode::Default,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            RenderMode::Default => "default",
            RenderMode::NoDmabuf => "no-dmabuf",
            RenderMode::Cpu => "cpu",
            RenderMode::NoCompositing => "no-compositing",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RenderMode::Default => "Bawaan",
            RenderMode::NoDmabuf => "Matikan DMA-BUF",
            RenderMode::Cpu => "Render CPU",
            RenderMode::NoCompositing => "Matikan compositing",
        }
    }

    /// The environment variable this mode sets, if any.
    pub fn env_var(self) -> Option<&'static str> {
        match self {
            RenderMode::Default => None,
            RenderMode::NoDmabuf => Some("WEBKIT_DISABLE_DMABUF_RENDERER"),
            RenderMode::Cpu => Some("WEBKIT_SKIA_ENABLE_CPU_RENDERING"),
            RenderMode::NoCompositing => Some("WEBKIT_DISABLE_COMPOSITING_MODE"),
        }
    }
}

/// Variables to set for `mode`: none off Linux, and never one the user already set.
pub fn env_to_set(
    mode: RenderMode,
    linux: bool,
    is_set: impl Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    if !linux {
        return Vec::new();
    }
    match mode.env_var() {
        Some(name) if !is_set(name) => vec![(name, "1")],
        _ => Vec::new(),
    }
}

/// Marks which variable we set ourselves, so a restart does not mistake it for the user's.
pub const MARKER: &str = "HERDR_SHELL_RENDER_APPLIED";
/// State files above this size are ignored (default mode).
const MAX_STATE_BYTES: u64 = 1024 * 1024;

fn all_vars() -> impl Iterator<Item = &'static str> {
    RenderMode::ALL.into_iter().filter_map(RenderMode::env_var)
}

/// What to do with the environment at startup.
#[derive(Debug, PartialEq, Eq, Default)]
pub struct EnvPlan {
    pub remove: Vec<&'static str>,
    pub set: Vec<(&'static str, &'static str)>,
}

/// Removes a variable an earlier run of ours set (named by the marker), then decides
/// what to set. A variable the user set themselves is kept and never overridden.
pub fn plan(mode: RenderMode, linux: bool, get: impl Fn(&str) -> Option<String>) -> EnvPlan {
    let mut out = EnvPlan::default();
    if !linux {
        return out;
    }
    let ours = get(MARKER).and_then(|v| all_vars().find(|n| *n == v));
    if get(MARKER).is_some() {
        out.remove.extend(ours);
        out.remove.push(MARKER);
    }
    let is_set = |n: &str| Some(n) != ours && get(n).is_some();
    out.set = env_to_set(mode, true, is_set);
    out
}

/// Removes the variables we applied (marker-named) from this process; used before a restart.
pub fn clear_ours() {
    if let Ok(v) = std::env::var(MARKER) {
        if let Some(n) = all_vars().find(|n| *n == v) {
            // SAFETY: only called on startup and from the restart command; no code reads these concurrently.
            unsafe { std::env::remove_var(n) };
        }
        unsafe { std::env::remove_var(MARKER) };
    }
}

/// Reads `renderMode` from the state file text; missing, corrupt or unknown gives `Default`.
pub fn mode_from_state_text(text: &str) -> RenderMode {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("renderMode").and_then(|m| m.as_str().map(RenderMode::parse)))
        .unwrap_or(RenderMode::Default)
}

/// Where the saved pref lives right now: before the one-time migration has copied it,
/// still in the legacy "Herdr Shell" dir.
pub fn state_dir(new: &Path, legacy: Option<std::path::PathBuf>) -> std::path::PathBuf {
    match legacy {
        Some(old) if !new.join(crate::migrate::MARKER).exists() && old.exists() => old,
        _ => new.to_path_buf(),
    }
}

pub fn read_mode(state_file: &Path) -> RenderMode {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(state_file) else { return RenderMode::Default };
    if f.metadata().map(|m| m.len() > MAX_STATE_BYTES).unwrap_or(true) {
        return RenderMode::Default;
    }
    let mut text = String::new();
    match f.take(MAX_STATE_BYTES).read_to_string(&mut text) {
        Ok(_) => mode_from_state_text(&text),
        Err(_) => RenderMode::Default,
    }
}

/// Sets the WebKit variables from the saved pref. Must run before Tauri starts, while
/// the process is still single-threaded. A no-op off Linux.
pub fn apply_early() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let Some(dir) = crate::control::cli_data_dir() else { return };
    let dir = state_dir(&dir, crate::migrate::legacy_data_dir());
    let mode = read_mode(&dir.join(super::persist::STATE_FILE));
    let p = plan(mode, true, |n| std::env::var(n).ok());
    // SAFETY: called first thing in `main`, before any thread is spawned.
    unsafe {
        for n in &p.remove {
            std::env::remove_var(n);
        }
        for (k, v) in &p.set {
            std::env::set_var(k, v);
            std::env::set_var(MARKER, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_is_lenient() {
        assert_eq!(RenderMode::parse("cpu"), RenderMode::Cpu);
        assert_eq!(RenderMode::parse("no-dmabuf"), RenderMode::NoDmabuf);
        assert_eq!(RenderMode::parse("no-compositing"), RenderMode::NoCompositing);
        assert_eq!(RenderMode::parse("gpu"), RenderMode::Default);
        assert_eq!(RenderMode::parse(""), RenderMode::Default);
        for m in RenderMode::ALL {
            assert_eq!(RenderMode::parse(m.id()), m);
        }
    }

    #[test]
    fn state_text_reader_is_tolerant() {
        assert_eq!(mode_from_state_text(r#"{"renderMode":"cpu"}"#), RenderMode::Cpu);
        assert_eq!(mode_from_state_text(r#"{"renderMode":7}"#), RenderMode::Default);
        assert_eq!(mode_from_state_text("{}"), RenderMode::Default);
        assert_eq!(mode_from_state_text("not json {"), RenderMode::Default);
        assert_eq!(read_mode(Path::new("/definitely/missing/state.json")), RenderMode::Default);
    }

    #[test]
    fn state_dir_falls_back_to_legacy_until_migrated() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, old) = (tmp.path().join("new"), tmp.path().join("old"));
        // Legacy present, new not migrated yet: read the legacy state.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(state_dir(&new, Some(old.clone())), old);
        // No legacy dir resolvable or present: the new dir.
        assert_eq!(state_dir(&new, None), new);
        assert_eq!(state_dir(&new, Some(tmp.path().join("missing"))), new);
        // Migrated: always the new dir.
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join(crate::migrate::MARKER), "{}").unwrap();
        assert_eq!(state_dir(&new, Some(old)), new);
    }

    #[test]
    fn env_decision() {
        let none = |_: &str| false;
        assert_eq!(
            env_to_set(RenderMode::NoDmabuf, true, none),
            vec![("WEBKIT_DISABLE_DMABUF_RENDERER", "1")]
        );
        assert_eq!(env_to_set(RenderMode::Cpu, true, none), vec![("WEBKIT_SKIA_ENABLE_CPU_RENDERING", "1")]);
        assert_eq!(
            env_to_set(RenderMode::NoCompositing, true, none),
            vec![("WEBKIT_DISABLE_COMPOSITING_MODE", "1")]
        );
        assert!(env_to_set(RenderMode::Default, true, none).is_empty());
    }

    #[test]
    fn user_env_is_never_overridden() {
        assert!(env_to_set(RenderMode::Cpu, true, |n| n == "WEBKIT_SKIA_ENABLE_CPU_RENDERING").is_empty());
        assert_eq!(env_to_set(RenderMode::Cpu, true, |n| n == "OTHER").len(), 1);
    }

    #[test]
    fn non_linux_is_a_no_op() {
        for m in RenderMode::ALL {
            assert!(env_to_set(m, false, |_| false).is_empty());
        }
    }

    use std::collections::HashMap;

    /// Applies `plan` to a fake environment the way `apply_early` does.
    fn run(mode: RenderMode, env: &mut HashMap<String, String>) {
        let p = plan(mode, true, |n| env.get(n).cloned());
        for n in p.remove {
            env.remove(n);
        }
        for (k, v) in p.set {
            env.insert(k.into(), v.into());
            env.insert(MARKER.into(), k.into());
        }
    }

    #[test]
    fn restart_cpu_to_default_clears_our_var() {
        let mut env = HashMap::new();
        run(RenderMode::Cpu, &mut env);
        assert_eq!(env.get("WEBKIT_SKIA_ENABLE_CPU_RENDERING").map(String::as_str), Some("1"));
        run(RenderMode::Default, &mut env);
        assert!(env.is_empty());
    }

    #[test]
    fn restart_cpu_to_dmabuf_does_not_stack() {
        let mut env = HashMap::new();
        run(RenderMode::Cpu, &mut env);
        run(RenderMode::NoDmabuf, &mut env);
        assert!(!env.contains_key("WEBKIT_SKIA_ENABLE_CPU_RENDERING"));
        assert_eq!(env.get("WEBKIT_DISABLE_DMABUF_RENDERER").map(String::as_str), Some("1"));
        assert_eq!(env.get(MARKER).map(String::as_str), Some("WEBKIT_DISABLE_DMABUF_RENDERER"));
    }

    #[test]
    fn user_var_survives_and_is_not_marked() {
        let mut env = HashMap::from([("WEBKIT_SKIA_ENABLE_CPU_RENDERING".to_string(), "0".to_string())]);
        run(RenderMode::Cpu, &mut env);
        run(RenderMode::Default, &mut env);
        assert_eq!(env.get("WEBKIT_SKIA_ENABLE_CPU_RENDERING").map(String::as_str), Some("0"));
        assert!(!env.contains_key(MARKER));
    }

    #[test]
    fn bogus_marker_removes_only_itself() {
        let mut env = HashMap::from([(MARKER.to_string(), "HOME".to_string()), ("HOME".to_string(), "/x".to_string())]);
        run(RenderMode::Default, &mut env);
        assert_eq!(env.get("HOME").map(String::as_str), Some("/x"));
        assert!(!env.contains_key(MARKER));
    }

    #[test]
    fn oversized_state_file_is_ignored() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("state.json");
        std::fs::write(&f, r#"{"renderMode":"cpu"}"#).unwrap();
        assert_eq!(read_mode(&f), RenderMode::Cpu);
        let pad = " ".repeat(1024 * 1024 + 1);
        std::fs::write(&f, format!(r#"{{"renderMode":"cpu"}}{pad}"#)).unwrap();
        assert_eq!(read_mode(&f), RenderMode::Default);
    }
}
