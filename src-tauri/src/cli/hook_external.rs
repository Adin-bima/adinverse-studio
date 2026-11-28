//! `ExternalRule`: outward actions (push, PR, tracker calls …) may only run through the team
//! Makefile, one grant at a time. Fail closed: when the command cannot be understood in full
//! auto, it is denied. Like the other hook rules this is a guard rail, not a sandbox.

use super::hook_rules::{
    basename, is_assignment, matches, raw_segments, shell_dash_c, strip_prefix, substitutions, wrapped_gate, HookInput, HookRule,
    Verdict,
};
use crate::team::auto::makecall::{parse_make, resolve, validate_args, MakeCall};
use std::path::{Path, PathBuf};

pub const WRAPPERS: &[&str] = &["env", "sudo", "time", "nice", "command", "nohup", "timeout", "exec", "setsid", "stdbuf", "xargs"];
pub const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];

pub const GIT_BUILTINS: &[&str] = &[
    "add", "am", "apply", "archive", "bisect", "blame", "branch", "bundle", "checkout", "cherry", "cherry-pick", "clean",
    "clone", "commit", "config", "describe", "diff", "difftool", "fetch", "format-patch", "fsck", "gc", "grep", "init",
    "log", "ls-files", "ls-remote", "ls-tree", "merge", "merge-base", "mergetool", "mv", "notes", "pull", "push",
    "range-diff", "rebase", "reflog", "remote", "reset", "restore", "rev-list", "rev-parse", "revert", "rm", "send-email",
    "shortlog", "show", "show-ref", "sparse-checkout", "stash", "status", "submodule", "switch", "tag", "worktree",
    "cat-file", "hash-object", "update-index", "update-ref", "symbolic-ref", "for-each-ref", "name-rev", "version", "help",
    // Read-only plumbing (ruling Q11). `lfs` and `subtree` stay out: they can push.
    "check-ignore", "diff-tree", "diff-index", "diff-files", "show-branch", "merge-tree", "count-objects",
    "verify-commit", "whatchanged", "var", "stripspace", "prune",
];

const MAX_DEPTH: u8 = 3;
const MAX_CANDIDATES: usize = 8;
const TOO_DEEP: &str = "Perintah bersarang terlalu dalam";
const ONE_MAKEFILE: &str = "Satu Makefile per panggilan";
const HIDDEN: &str = "Perintah memakai sintaks shell yang belum diurai (variabel, substitusi, tanda bintang atau kurung) di posisi perintah; tulis perintahnya langsung";
const NO_TEAM_MAKEFILE: &str = "Makefile tim tidak ditemukan untuk tim ini; make dengan -f atau -C tidak boleh dijalankan";
const ALONE: &str = "Makefile tim harus dipanggil sendirian, tanpa pipe atau redirect, tanpa VAR= di depan atau perintah lain";

/// `5`, `1.5`, `30s`, `2m` … (`timeout`'s duration).
fn durationish(w: &str) -> bool {
    let body = w.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(w);
    !body.is_empty() && body.starts_with(|c: char| c.is_ascii_digit()) && body.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Looks through wrappers (`sudo`, `timeout 5`, `xargs -n1` …), `sh -c '<cmd>'`, `eval <cmd>` and
/// the heavy gate wrapper. Where an option may or may not take a value (`xargs -r git push`) every
/// plausible start of the real command is returned. More than 3 levels deep is an `Err`.
pub fn expand(seg: &[String], depth: u8) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    expand_into(seg, depth, &mut out)?;
    Ok(out)
}

fn expand_into(seg: &[String], depth: u8, out: &mut Vec<Vec<String>>) -> Result<(), String> {
    let (_, rest) = strip_prefix(seg);
    let Some(first) = rest.first() else { return Ok(()) };
    if wrapped_gate(&rest).is_some() {
        return match rest.iter().position(|w| w == "--") {
            Some(p) => expand_into(&rest[p + 1..], depth, out),
            None => Ok(()),
        };
    }
    let base = basename(first);
    if WRAPPERS.contains(&base) {
        return expand_wrapper(&rest[1..], depth, out);
    }
    let inner = if SHELLS.contains(&base) {
        shell_dash_c(&rest).map(str::to_string)
    } else if base == "eval" {
        Some(rest[1..].join(" "))
    } else if first.contains(char::is_whitespace) {
        // `env -S 'git push'`: one word that holds a whole command.
        Some(rest.join(" "))
    } else {
        None
    };
    match inner {
        Some(cmd) => {
            if depth >= MAX_DEPTH {
                return Err(TOO_DEEP.into());
            }
            for s in raw_segments(&cmd) {
                expand_into(&s, depth + 1, out)?;
            }
            Ok(())
        }
        None => {
            out.push(rest);
            Ok(())
        }
    }
}

fn expand_wrapper(words: &[String], depth: u8, out: &mut Vec<Vec<String>>) -> Result<(), String> {
    let mut i = 0;
    let mut tried = 0;
    while i < words.len() && tried < MAX_CANDIDATES {
        expand_into(&words[i..], depth, out)?;
        tried += 1;
        let w = &words[i];
        let value_of_option = i > 0 && words[i - 1].starts_with('-') && !words[i - 1].contains('=');
        if !(w.starts_with('-') || is_assignment(w) || durationish(w) || value_of_option) {
            break;
        }
        i += 1;
    }
    Ok(())
}

const GIT_VALUE_OPTS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env"];

/// Index of the git subcommand: global options (and the value of the ones that take one) skipped.
fn git_sub_index(seg: &[String]) -> usize {
    let mut i = 1;
    while let Some(w) = seg.get(i) {
        if !w.starts_with('-') {
            break;
        }
        i += if GIT_VALUE_OPTS.contains(&w.as_str()) { 2 } else { 1 };
    }
    i.min(seg.len())
}

/// `["git", <sub>, …]` without git's global options; `None` when the first word is not git.
pub fn git_normalize(seg: &[String]) -> Option<Vec<String>> {
    if basename(seg.first()?) != "git" {
        return None;
    }
    let mut out = vec!["git".to_string()];
    out.extend(seg[git_sub_index(seg)..].iter().cloned());
    Some(out)
}

/// `git -c alias.x=… …` or `git config … alias.x …` (a read such as `--get` or `--list` is fine).
pub fn is_git_alias_write(seg: &[String]) -> bool {
    if seg.first().is_none_or(|w| basename(w) != "git") {
        return false;
    }
    let sub = git_sub_index(seg);
    let is_alias = |w: &str| w.to_ascii_lowercase().starts_with("alias.");
    let mut i = 1;
    while i < sub {
        let w = seg[i].as_str();
        if matches!(w, "-c" | "--config-env") && seg.get(i + 1).is_some_and(|v| is_alias(v)) {
            return true;
        }
        if w.strip_prefix("--config-env=").is_some_and(is_alias) {
            return true;
        }
        i += 1;
    }
    if seg.get(sub).map(String::as_str) != Some("config") {
        return false;
    }
    let rest = &seg[sub + 1..];
    let read = rest.iter().any(|w| matches!(w.as_str(), "--get" | "--get-all" | "--list" | "-l" | "--get-regexp"));
    !read && rest.iter().any(|w| is_alias(w))
}

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| c.is_whitespace() || ";&|()<>`$\"'".contains(c))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// The pattern's words appear one after another anywhere in the command text (quotes and shell
/// punctuation ignored, case ignored; the first word compares by basename).
pub fn words_contain(cmd: &str, pattern: &str) -> bool {
    let pat = tokens(pattern);
    let text = tokens(cmd);
    if pat.is_empty() || pat.len() > text.len() {
        return false;
    }
    text.windows(pat.len()).any(|win| {
        win.iter().zip(&pat).enumerate().all(|(i, (t, p))| if i == 0 { basename(t) == basename(p) } else { t == p })
    })
}

pub fn deny_external(pattern: &str, targets: &[String], makefile: Option<&Path>) -> String {
    let mut s = format!(
        "Perintah tindakan keluar ({pattern}) tidak boleh dijalankan langsung. Panggil request_approval {{target, summary, args}}, lalu jalankan perintah make yang diberikan. Target: {}.",
        targets.join(", ")
    );
    if makefile.is_none() {
        s.push_str(" Makefile tim belum diatur di STUDIO.md.");
    }
    s
}

#[derive(Debug, Clone, Default)]
pub struct ExternalCtx {
    pub patterns: Vec<String>,
    pub full_auto: bool,
    pub team_member: bool,
    pub makefile: Option<PathBuf>,
    pub targets: Vec<String>,
    pub cwd: PathBuf,
    pub single_segment: bool,
}

pub struct ExternalRule {
    pub ctx: ExternalCtx,
}

fn same_file(a: &Path, b: &Path, cwd: &Path) -> bool {
    resolve(a, cwd) == resolve(b, cwd)
}

/// Could this `make` call (that did not parse) end up reading the team Makefile? Every word is
/// tried as a path and as a directory, so combined flags (`-sf x`) cannot hide it. With `loose`
/// (an earlier `cd`) only the file name has to agree.
fn could_be_team(words: &[String], cwd: &Path, team: &Path, loose: bool) -> bool {
    if words.len() > 30 {
        return true;
    }
    let team = resolve(team, cwd);
    let team_name = team.file_name().map(|n| n.to_string_lossy().into_owned());
    let has_file_opt = words.iter().skip(1).any(|w| {
        w.starts_with("--file") || w.starts_with("--makefile") || (w.starts_with('-') && !w.starts_with("--") && w[1..].contains('f'))
    });
    let mut paths: Vec<&str> = Vec::new();
    let mut owned: Vec<String> = Vec::new();
    for w in words.iter().skip(1) {
        paths.push(w);
        if let Some((_, v)) = w.split_once('=') {
            owned.push(v.to_string());
        }
        if w.starts_with('-') {
            owned.extend((1..w.len()).filter(|k| w.is_char_boundary(*k)).map(|k| w[k..].to_string()));
        }
    }
    paths.extend(owned.iter().map(String::as_str));
    let mut bases = vec![cwd.to_path_buf()];
    bases.extend(paths.iter().map(|p| resolve(Path::new(p), cwd)));
    for base in &bases {
        for p in &paths {
            if resolve(Path::new(p), base) == team {
                return true;
            }
        }
        if !has_file_opt {
            for n in ["GNUmakefile", "makefile", "Makefile"] {
                if resolve(&base.join(n), cwd) == team {
                    return true;
                }
            }
        }
    }
    loose
        && team_name.is_some_and(|n| {
            paths.iter().any(|p| Path::new(p).file_name().is_some_and(|f| f.to_string_lossy() == n))
                || (!has_file_opt && ["GNUmakefile", "makefile", "Makefile"].contains(&n.as_str()))
        })
}

impl ExternalRule {
    fn deny(&self, pattern: &str) -> Verdict {
        Verdict::Deny(deny_external(pattern, &self.ctx.targets, self.ctx.makefile.as_deref()))
    }

    /// The team Makefile call in `command`, when it is the strict legitimate form (alone, no
    /// prefix, registered target, valid args, team member). The caller still needs a grant.
    pub fn team_call(&self, command: &str) -> Option<MakeCall> {
        let ctx = &self.ctx;
        let team = ctx.makefile.as_ref()?;
        if !ctx.team_member || !ctx.single_segment {
            return None;
        }
        let raws = raw_segments(command);
        let [seg] = raws.as_slice() else { return None };
        if !strip_prefix(seg).0.is_empty() {
            return None;
        }
        let call = parse_make(seg, &ctx.cwd)?.ok()?;
        (same_file(&call.makefile, team, &ctx.cwd) && ctx.targets.contains(&call.target) && validate_args(&call.args).is_ok())
            .then_some(call)
    }

    /// Full auto only: a pattern word sequence anywhere in the text (`rg "git push" docs`).
    pub fn anywhere(&self, command: &str) -> Option<Verdict> {
        if !self.ctx.full_auto {
            return None;
        }
        let p = self.ctx.patterns.iter().find(|p| words_contain(command, p))?;
        self.team_call(command).is_none().then(|| self.deny(p))
    }

    /// Walks the raw segments of the whole command (ruling Q7: the stripped segment `evaluate`
    /// passes in hides the assignment prefix, so it is ignored).
    pub fn scan(&self, command: &str) -> Option<Verdict> {
        let ctx = &self.ctx;
        if let Some(v) = self.anywhere(command) {
            return Some(v);
        }
        // (raw segment, its expansions, may it be the strict team Makefile call). Bodies of
        // `$(...)` and backticks are checked like any segment but are never "alone".
        let mut items: Vec<(Vec<String>, Vec<Vec<String>>, bool)> = Vec::new();
        let bodies = substitutions(command);
        let texts = std::iter::once((command, true)).chain(bodies.iter().map(|b| (b.as_str(), false)));
        for (text, top) in texts {
            for raw in raw_segments(text) {
                match expand(&raw, 0) {
                    Ok(v) => items.push((raw, v, top)),
                    Err(e) if ctx.full_auto => return Some(Verdict::Deny(e)),
                    Err(_) => items.push((raw.clone(), vec![strip_prefix(&raw).1], top)),
                }
            }
        }
        let cd_seen = items.iter().flat_map(|(_, v, _)| v).any(|e| e.first().is_some_and(|w| matches!(basename(w), "cd" | "pushd" | "popd")));
        for (raw, expanded, top) in &items {
            let direct = *top && expanded.len() == 1 && expanded[0] == *raw;
            for e in expanded {
                if let Some(v) = self.check_segment(e, direct, cd_seen) {
                    return Some(v);
                }
            }
        }
        None
    }

    fn check_segment(&self, e: &[String], direct: bool, cd_seen: bool) -> Option<Verdict> {
        let ctx = &self.ctx;
        let norm = git_normalize(e);
        // Unexpanded shell syntax in command position hides what runs (`$G push`, `git${IFS}push`,
        // `git $'push'`): a team pane cannot be told what it is, so it is refused.
        if ctx.team_member {
            let hidden = |w: &str| w.contains(['$', '`', '\\', '*', '?', '[', '{']) && w != "[" && w != "[[";
            if e.first().is_some_and(|w| hidden(w)) || norm.as_ref().and_then(|n| n.get(1)).is_some_and(|w| hidden(w)) {
                return Some(Verdict::Deny(HIDDEN.into()));
            }
        }
        if norm.is_some() {
            if is_git_alias_write(e) {
                return Some(Verdict::Deny("Alias git tidak diizinkan di pane Studio".into()));
            }
            if ctx.full_auto {
                if let Some(sub) = norm.as_ref().and_then(|n| n.get(1)) {
                    if !GIT_BUILTINS.contains(&sub.as_str()) {
                        return Some(Verdict::Deny(format!("Alias git tidak diizinkan di mode full auto: git {sub}")));
                    }
                }
            }
        }
        for p in &ctx.patterns {
            if matches(e, p) || norm.as_deref().is_some_and(|n| matches(n, p)) {
                return Some(self.deny(p));
            }
        }
        let Some(team) = ctx.makefile.as_ref() else {
            // A team member whose team Makefile cannot be found: no `make` that names a file or
            // directory may run (it could be the team Makefile under another name).
            let is_make = e.first().is_some_and(|w| matches!(basename(w), "make" | "gmake"));
            let names_path = e.iter().skip(1).any(|w| {
                w.starts_with("--file") || w.starts_with("--makefile") || w.starts_with("--directory")
                    || (w.starts_with('-') && !w.starts_with("--") && w[1..].contains(['f', 'C']))
            });
            return (ctx.team_member && is_make && names_path).then(|| Verdict::Deny(NO_TEAM_MAKEFILE.into()));
        };
        let parsed = parse_make(e, &ctx.cwd)?;
        if matches!(&parsed, Err(m) if m == ONE_MAKEFILE) {
            return Some(Verdict::Deny(ONE_MAKEFILE.into()));
        }
        let is_team = match &parsed {
            Ok(c) => same_file(&c.makefile, team, &ctx.cwd) || (cd_seen && could_be_team(e, &ctx.cwd, team, true)),
            Err(_) => could_be_team(e, &ctx.cwd, team, cd_seen),
        };
        if !is_team {
            return None;
        }
        if !ctx.team_member {
            return Some(Verdict::Deny("Makefile tim hanya untuk anggota tim Studio; minta orchestrator".into()));
        }
        if !ctx.single_segment || !direct {
            return Some(Verdict::Deny(ALONE.into()));
        }
        let call = match parsed {
            Ok(c) => c,
            Err(m) if m.starts_with("Satu target") => return Some(Verdict::Deny(format!("{m} (sendirian, tanpa pipe atau redirect)"))),
            Err(m) => return Some(Verdict::Deny(m)),
        };
        if !ctx.targets.contains(&call.target) {
            return Some(Verdict::Deny(format!("Target {} bukan tindakan keluar terdaftar", call.target)));
        }
        if let Err(m) = validate_args(&call.args) {
            return Some(Verdict::Deny(m));
        }
        None
    }
}

impl HookRule for ExternalRule {
    fn check(&self, _seg: &[String], input: &HookInput) -> Option<Verdict> {
        self.scan(&input.command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::hook_rules::evaluate;
    use std::fs;

    struct Fx {
        _t: tempfile::TempDir,
        dir: PathBuf,
    }

    fn fx() -> Fx {
        let t = tempfile::tempdir().unwrap();
        let dir = fs::canonicalize(t.path()).unwrap();
        fs::create_dir_all(dir.join("ops")).unwrap();
        fs::write(dir.join("ops/studio.mk"), "push:\n\t@true\n").unwrap();
        fs::write(dir.join("Makefile"), "test:\n\t@true\n").unwrap();
        Fx { _t: t, dir }
    }

    fn rule(f: &Fx, full_auto: bool, member: bool, cmd: &str) -> ExternalRule {
        ExternalRule {
            ctx: ExternalCtx {
                patterns: crate::team::auto::policy::BUILTIN_EXTERNAL.iter().map(|s| s.to_string()).collect(),
                full_auto,
                team_member: member,
                makefile: Some(f.dir.join("ops/studio.mk")),
                targets: crate::studio::project::MAKE_TARGETS.iter().map(|s| s.to_string()).collect(),
                cwd: f.dir.clone(),
                single_segment: raw_segments(cmd).len() == 1,
            },
        }
    }

    fn verdict(f: &Fx, full_auto: bool, member: bool, cmd: &str) -> Verdict {
        let r = rule(f, full_auto, member, cmd);
        evaluate(&[&r], &HookInput { command: cmd.into(), holds_browser_lease: None })
    }

    fn deny(v: Verdict) -> String {
        match v {
            Verdict::Deny(t) => t,
            Verdict::Allow => panic!("diharapkan Deny"),
        }
    }

    #[test]
    fn disguised_patterns() {
        let f = fx();
        for cmd in [
            "git -C . push",
            "git --git-dir=.git push origin x",
            "git --git-dir .git push origin x",
            "bash -c \"git push origin x\"",
            "sh -lc 'cd a && gh pr create'",
            "eval git push",
            "xargs git push < f",
            "xargs -r git push < f",
            "FOO=1 timeout 5 gh pr create",
            "nohup git push &",
            "sudo -u root git push",
            "nice -n 5 gh pr create",
            "adinverse-studio-cli heavy -- git push",
            "env -S 'git push'",
            "/usr/bin/git push",
        ] {
            let t = deny(verdict(&f, false, false, cmd));
            assert!(t.contains("request_approval"), "{cmd}: {t}");
        }
        for cmd in ["git -c alias.p=push p", "git config alias.p push", "git config --global alias.p '!git push'"] {
            assert!(deny(verdict(&f, false, false, cmd)).contains("Alias git"), "{cmd}");
        }
        assert!(deny(verdict(&f, false, false, "git push --help")).contains("request_approval"));
        for cmd in ["git status", "git log --oneline", "git config --get alias.p", "git -C x diff", "time git status", "timeout 5 ls"] {
            assert_eq!(verdict(&f, false, false, cmd), Verdict::Allow, "{cmd}");
        }
        assert!(!deny(verdict(&f, false, false, "git push")).contains("Makefile tim belum"));
        let mut r = rule(&f, false, false, "git push");
        r.ctx.makefile = None;
        assert!(deny(evaluate(&[&r], &HookInput { command: "git push".into(), holds_browser_lease: None })).contains("Makefile tim belum diatur di STUDIO.md"));
    }

    #[test]
    fn anywhere_only_in_auto() {
        let f = fx();
        assert_eq!(verdict(&f, false, true, "rg \"git push\" docs"), Verdict::Allow);
        assert!(deny(verdict(&f, true, true, "rg \"git push\" docs")).contains("request_approval"));
        assert_eq!(verdict(&f, false, true, "git sync"), Verdict::Allow);
        assert!(deny(verdict(&f, true, true, "git sync")).contains("Alias git tidak diizinkan di mode full auto: git sync"));
        assert_eq!(verdict(&f, true, true, "git status"), Verdict::Allow);
        assert_eq!(verdict(&f, true, true, "git check-ignore x"), Verdict::Allow);
        assert!(matches!(verdict(&f, true, true, "git lfs push"), Verdict::Deny(_)));
        let deep = "bash -c \"bash -c 'bash -c \\\"bash -c x\\\"'\"";
        assert!(deny(verdict(&f, true, true, deep)).contains("terlalu dalam"));
        assert_eq!(verdict(&f, false, true, deep), Verdict::Allow);
    }

    #[test]
    fn team_makefile_rules() {
        let f = fx();
        let ok = "make -f ops/studio.mk push BRANCH=fe-1";
        let r = rule(&f, false, true, ok);
        assert_eq!(r.scan(ok), None);
        assert_eq!(r.team_call(ok).unwrap().target, "push");
        let full = rule(&f, true, true, ok);
        assert_eq!(full.scan(ok), None, "the legit call is exempt from the anywhere check");
        assert!(deny(verdict(&f, false, true, "cd x && make -f ops/studio.mk push")).contains("harus dipanggil sendirian"));
        assert!(deny(verdict(&f, false, true, "cd ops && make -f studio.mk push")).contains("harus dipanggil sendirian"));
        assert!(deny(verdict(&f, false, true, "MAKEFLAGS=-e make -f ops/studio.mk push")).contains("harus dipanggil sendirian"));
        assert!(deny(verdict(&f, false, true, "timeout 5 make -f ops/studio.mk push")).contains("harus dipanggil sendirian"));
        assert!(deny(verdict(&f, false, true, "make -f ops/studio.mk push | tee x")).contains("harus dipanggil sendirian"));
        assert!(deny(verdict(&f, false, true, "make -f ops/studio.mk push 2>&1")).contains("tanpa pipe atau redirect"));
        assert!(deny(verdict(&f, false, true, "make -f ops/studio.mk lint")).contains("bukan tindakan keluar"));
        assert!(deny(verdict(&f, false, false, ok)).contains("hanya untuk anggota tim"));
        assert!(deny(verdict(&f, false, true, "make -f ops/studio.mk push BRANCH='$(shell id)'")).contains("Nilai BRANCH"));
        assert!(deny(verdict(&f, false, true, "make -e -f ops/studio.mk push")).contains("tidak diizinkan"));
        assert!(deny(verdict(&f, false, true, "make -sf ops/studio.mk push")).contains("tidak diizinkan"));
        assert!(deny(verdict(&f, false, true, "make '--eval=x:;id' -f ops/studio.mk push")).contains("tidak diizinkan"));
        assert!(deny(verdict(&f, false, true, "make -f ops/studio.mk push open-pr")).contains("Satu target"));
        assert_eq!(deny(verdict(&f, false, true, "make -f a -f ops/studio.mk push")), "Satu Makefile per panggilan");
        assert_eq!(deny(verdict(&f, false, true, "make -f ops/studio.mk -f a push")), "Satu Makefile per panggilan");
        assert_eq!(verdict(&f, false, true, "make test"), Verdict::Allow);
        assert_eq!(verdict(&f, false, true, "make -j4 test"), Verdict::Allow);
        assert_eq!(verdict(&f, false, false, "make -f other.mk test"), Verdict::Allow);
        assert_eq!(verdict(&f, true, true, "make test"), Verdict::Allow);
        assert!(r.team_call("cd x && make -f ops/studio.mk push").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_team_makefile_is_still_the_team_makefile() {
        let f = fx();
        std::os::unix::fs::symlink(f.dir.join("ops/studio.mk"), f.dir.join("x.mk")).unwrap();
        let cmd = "make -f x.mk push";
        assert_eq!(verdict(&f, false, true, cmd), Verdict::Allow, "legit form, grant still needed");
        assert!(rule(&f, false, true, cmd).team_call(cmd).is_some());
        assert!(deny(verdict(&f, false, false, cmd)).contains("hanya untuk anggota tim"));
    }

    #[test]
    fn helpers() {
        let w = |s: &str| shell_words::split(s).unwrap();
        assert_eq!(git_normalize(&w("git -C x -c a=b --no-pager push origin")).unwrap(), w("git push origin"));
        assert_eq!(git_normalize(&w("ls")), None);
        assert!(words_contain("echo 'Git' \"PUSH\"", "git push"));
        assert!(!words_contain("git -C . push", "git push"));
        assert!(words_contain("x;(git push)", "git push"));
        assert_eq!(expand(&w("FOO=1 sudo -u a timeout 5 ls"), 0).unwrap().iter().any(|s| s == &w("ls")), true);
        assert_eq!(deny_external("git push", &["push".into(), "open-pr".into()], None), "Perintah tindakan keluar (git push) tidak boleh dijalankan langsung. Panggil request_approval {target, summary, args}, lalu jalankan perintah make yang diberikan. Target: push, open-pr. Makefile tim belum diatur di STUDIO.md.");
    }

    // ---- 3c fix wave -----------------------------------------------------------------------

    /// I1: unexpanded shell syntax in command position, in Manual and in full auto.
    #[test]
    fn hidden_command_words_are_denied_for_team_members() {
        let f = fx();
        for full_auto in [false, true] {
            for cmd in [
                "G=git; $G push origin main",
                "git${IFS}push origin main",
                "git $'push' origin x",
                "git \\\npush origin x",
                "git pu* origin x",
                "${G:-git} push",
                "git ${S} origin x",
            ] {
                assert!(matches!(verdict(&f, full_auto, true, cmd), Verdict::Deny(_)), "full_auto={full_auto}: {cmd}");
            }
        }
        // The same words are plain text outside a team pane, and an ordinary `[` test is fine.
        assert_eq!(verdict(&f, false, false, "echo $HOME"), Verdict::Allow);
        assert_eq!(verdict(&f, false, true, "[ -f x ] && echo ok"), Verdict::Allow);
        assert_eq!(verdict(&f, false, true, "echo $HOME; ls *.md"), Verdict::Allow);
    }

    #[test]
    fn line_continuation_is_joined() {
        let f = fx();
        for full_auto in [false, true] {
            assert!(matches!(verdict(&f, full_auto, true, "git \\\n  push origin x"), Verdict::Deny(_)));
            assert!(matches!(verdict(&f, full_auto, false, "git pu\\\nsh origin x"), Verdict::Deny(_)));
        }
    }

    /// I2: substitution bodies and control-flow keywords, in every mode.
    #[test]
    fn substitutions_and_keywords_are_looked_into() {
        let f = fx();
        for full_auto in [false, true] {
            for cmd in [
                "echo $(git push origin x)",
                "x=`gh pr create --fill`",
                "if true; then (git push); fi",
                "if true; then git push; fi",
                "for b in a; do git push origin $b; done",
                "echo \"$(echo $(git push))\"",
                "cat <(git push origin x)",
                "echo $(make -f ops/studio.mk push BRANCH=x)",
            ] {
                assert!(matches!(verdict(&f, full_auto, true, cmd), Verdict::Deny(_)), "full_auto={full_auto}: {cmd}");
            }
            assert_eq!(verdict(&f, full_auto, true, "echo $(git status) `date`"), Verdict::Allow);
            // Single quotes keep it literal.
            assert_eq!(verdict(&f, false, true, "echo '$(git push)'"), Verdict::Allow);
        }
    }

    /// C1/C2: a member whose team Makefile cannot be found may not run a `make` naming a file.
    #[test]
    fn member_without_makefile_cannot_make_f() {
        let f = fx();
        for full_auto in [false, true] {
            let mut r = rule(&f, full_auto, true, "x");
            r.ctx.makefile = None;
            for cmd in ["make -f ops/studio.mk push BRANCH=x", "make -sf ops/studio.mk push", "make --file=ops/studio.mk push", "make -C ops push"] {
                r.ctx.single_segment = true;
                let v = evaluate(&[&r], &HookInput { command: cmd.into(), holds_browser_lease: None });
                assert!(matches!(v, Verdict::Deny(_)), "{cmd}");
            }
            r.ctx.single_segment = true;
            let v = evaluate(&[&r], &HookInput { command: "make test".into(), holds_browser_lease: None });
            assert_eq!(v, Verdict::Allow);
        }
    }
}
