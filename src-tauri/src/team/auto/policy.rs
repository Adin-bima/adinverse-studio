//! Full-auto preconditions and the policy snapshot taken when the mode is chosen.

use crate::studio::project::{ProjectLayer, DONE_SECTION};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const BUILTIN_EXTERNAL: &[&str] = &[
    "git push",
    "git send-email",
    "gh pr",
    "gh issue",
    "gh release",
    "gh api",
    "glab mr",
    "glab api",
];
pub const MAX_MAKEFILE_BYTES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoPolicy {
    pub allow: Vec<String>,
    pub targets: Vec<String>,
    pub patterns: Vec<String>,
    pub makefile: String,
    pub makefile_text: String,
    pub taken_ms: u64,
}

pub(crate) fn canon(p: PathBuf) -> PathBuf {
    std::fs::canonicalize(&p).unwrap_or(p)
}

/// Reasons full auto cannot be chosen, in a fixed order; empty means it can.
pub fn full_auto_blockers(enabled: bool, layer: Option<&ProjectLayer>) -> Vec<String> {
    if !enabled {
        return vec!["Fitur tim belum aktif di Pengaturan".into()];
    }
    let Some(layer) = layer else {
        return vec!["STUDIO.md tidak ditemukan untuk project ini".into()];
    };
    let mut out = Vec::new();
    if let Some(e) = layer.errors.first() {
        out.push(format!("STUDIO.md punya error: {e}"));
    }
    if !layer.has_done_definition() {
        out.push(format!("Bagian '## {DONE_SECTION}' tidak ada di STUDIO.md"));
    }
    match layer.makefile_path() {
        None => out.push("auto.makefile belum diisi di STUDIO.md".into()),
        Some(p) => match std::fs::metadata(&p) {
            Ok(m) if m.is_file() => {
                if m.len() > MAX_MAKEFILE_BYTES as u64 {
                    out.push("Makefile tim lebih dari 64 KB".into());
                }
            }
            _ => out.push(format!("Makefile tim tidak ditemukan: {}", p.display())),
        },
    }
    out
}

pub fn take_policy(layer: &ProjectLayer, allow: &[String], now_ms: u64) -> Result<AutoPolicy, String> {
    if let Some(e) = full_auto_blockers(true, Some(layer)).into_iter().next() {
        return Err(e);
    }
    let path = layer.makefile_path().ok_or("auto.makefile belum diisi di STUDIO.md")?;
    let makefile = canon(path.clone());
    let makefile_text = std::fs::read_to_string(&makefile)
        .map_err(|_| format!("Makefile tim tidak ditemukan: {}", path.display()))?;
    let targets = layer.external_targets();
    let allow = allow.iter().filter(|a| targets.contains(a)).cloned().collect();
    let mut patterns: Vec<String> = Vec::new();
    for p in BUILTIN_EXTERNAL.iter().map(|s| s.to_string()).chain(layer.front.auto.external_patterns.iter().cloned()) {
        if !patterns.contains(&p) {
            patterns.push(p);
        }
    }
    Ok(AutoPolicy {
        allow,
        targets,
        patterns,
        makefile: makefile.to_string_lossy().into_owned(),
        makefile_text,
        taken_ms: now_ms,
    })
}

/// The snapshot of a Manual team: the same patterns and targets as `take_policy`, but never
/// refused. A Makefile that is missing or too big is left out (empty path); the hook then
/// denies every `make` for that team.
pub fn take_policy_lenient(layer: &ProjectLayer, now_ms: u64) -> AutoPolicy {
    let mut patterns: Vec<String> = Vec::new();
    for p in BUILTIN_EXTERNAL.iter().map(|s| s.to_string()).chain(layer.front.auto.external_patterns.iter().cloned()) {
        if !patterns.contains(&p) {
            patterns.push(p);
        }
    }
    let found = layer.makefile_path().map(canon).and_then(|p| {
        let text = std::fs::read_to_string(&p).ok().filter(|t| t.len() <= MAX_MAKEFILE_BYTES)?;
        Some((p, text))
    });
    let (makefile, makefile_text) = match found {
        Some((p, t)) => (p.to_string_lossy().into_owned(), t),
        None => (String::new(), String::new()),
    };
    AutoPolicy { allow: Vec::new(), targets: layer.external_targets(), patterns, makefile, makefile_text, taken_ms: now_ms }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::project::parse_studio;
    use std::fs;
    use std::path::Path;

    fn layer(dir: &Path, front: &str, done: bool) -> ProjectLayer {
        let body = if done { "## Definisi selesai\nLolos review.\n" } else { "## Lain\nx\n" };
        parse_studio(&format!("---\n{front}\n---\n{body}"), &dir.join("STUDIO.md"))
    }

    #[test]
    fn blockers_in_order() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let full = "auto:\n  makefile: ops/studio.mk";
        let l = layer(d, full, true);
        assert_eq!(full_auto_blockers(false, Some(&l)), vec!["Fitur tim belum aktif di Pengaturan"]);
        assert_eq!(full_auto_blockers(true, None), vec!["STUDIO.md tidak ditemukan untuk project ini"]);
        let l2 = layer(d, full, false);
        assert!(full_auto_blockers(true, Some(&l2)).contains(&"Bagian '## Definisi selesai' tidak ada di STUDIO.md".to_string()));
        let l3 = layer(d, "version: 1", true);
        assert_eq!(full_auto_blockers(true, Some(&l3)), vec!["auto.makefile belum diisi di STUDIO.md"]);
        let b = full_auto_blockers(true, Some(&l));
        assert_eq!(b.len(), 1);
        assert!(b[0].starts_with("Makefile tim tidak ditemukan: "), "{b:?}");
        fs::create_dir_all(d.join("ops")).unwrap();
        fs::write(d.join("ops/studio.mk"), "x".repeat(70 * 1024)).unwrap();
        assert_eq!(full_auto_blockers(true, Some(&l)), vec!["Makefile tim lebih dari 64 KB"]);
        fs::write(d.join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        assert!(full_auto_blockers(true, Some(&l)).is_empty());
    }

    #[test]
    fn blocker_for_studio_error_and_both_order() {
        let t = tempfile::tempdir().unwrap();
        let l = layer(t.path(), "bogus: 1", false);
        let b = full_auto_blockers(true, Some(&l));
        assert!(b[0].starts_with("STUDIO.md punya error: "), "{b:?}");
        assert_eq!(b[1], "Bagian '## Definisi selesai' tidak ada di STUDIO.md");
    }

    #[test]
    fn take_policy_filters_and_snapshots() {
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap();
        fs::create_dir_all(d.join("ops")).unwrap();
        fs::write(d.join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("ops/studio.mk"), d.join("link.mk")).unwrap();
        let mk = if cfg!(unix) { "link.mk" } else { "ops/studio.mk" };
        let l = layer(&d, &format!("auto:\n  makefile: {mk}\n  external_patterns:\n    - ./scripts/rilis.sh\n    - git push"), true);
        let p = take_policy(&l, &["push".into(), "hapus-semua".into()], 42).unwrap();
        assert_eq!(p.allow, vec!["push"]);
        assert!(p.patterns.contains(&"git push".to_string()));
        assert!(p.patterns.contains(&"./scripts/rilis.sh".to_string()));
        assert_eq!(p.patterns.iter().filter(|x| *x == "git push").count(), 1);
        assert_eq!(p.makefile_text, "push:\n\t@true\n");
        assert_eq!(p.makefile, d.join("ops/studio.mk").to_string_lossy());
        assert_eq!(p.taken_ms, 42);
        let bad = layer(&d, "version: 1", true);
        assert_eq!(take_policy(&bad, &[], 0).unwrap_err(), "auto.makefile belum diisi di STUDIO.md");
    }

    #[test]
    fn lenient_policy_never_refuses() {
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap();
        let l = layer(&d, "auto:\n  makefile: ops/studio.mk\n  external_patterns:\n    - ./scripts/rilis.sh", false);
        // No Makefile on disk and no done-definition: still a snapshot, with patterns and no Makefile.
        let p = take_policy_lenient(&l, 7);
        assert!(p.makefile.is_empty() && p.makefile_text.is_empty());
        assert!(p.patterns.contains(&"git push".to_string()) && p.patterns.contains(&"./scripts/rilis.sh".to_string()));
        assert_eq!(p.taken_ms, 7);
        fs::create_dir_all(d.join("ops")).unwrap();
        fs::write(d.join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        let p = take_policy_lenient(&l, 8);
        assert_eq!(p.makefile, d.join("ops/studio.mk").to_string_lossy());
        assert_eq!(p.makefile_text, "push:\n\t@true\n");
        fs::write(d.join("ops/studio.mk"), "x".repeat(70 * 1024)).unwrap();
        assert!(take_policy_lenient(&l, 9).makefile.is_empty());
    }
}
