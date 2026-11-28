//! Pure rules for the `PreToolUse` hook: split a Bash command into segments and decide
//! whether a segment must go through the heavy or browser gate.
//!
//! Known limits: `xargs` is not looked into by the heavy and browser rules, and command
//! substitution is only looked into by the outward-action rule (`hook_external`); the hook is a
//! guard rail, not a sandbox.

pub const BUILTIN_BROWSER: &[&str] = &[
    "playwright",
    "playwright-cli",
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "firefox",
    "npx playwright",
    "bunx playwright",
    "pnpm exec playwright",
    "pnpm dlx playwright",
];

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Deny(String),
}

pub struct HookInput {
    pub command: String,
    /// `None` = the GUI is not running.
    pub holds_browser_lease: Option<bool>,
}

pub trait HookRule {
    fn check(&self, seg: &[String], input: &HookInput) -> Option<Verdict>;
}

const PREFIX_WORDS: &[&str] = &["env", "sudo", "time", "nice", "command"];
const WRAPPERS: &[&str] = &["adinverse-studio-cli", "herdr-shell-cli"];

pub fn basename(word: &str) -> &str {
    let b = word.rsplit(['/', '\\']).next().unwrap_or(word);
    b.strip_suffix(".exe").unwrap_or(b)
}

/// Splits at `&&`, `||`, `;`, `|`, `&` and newlines outside quotes. `&` inside a redirect
/// (`2>&1`, `&>`) is not a separator.
fn split_pieces(cmd: &str) -> Vec<String> {
    let chars: Vec<char> = cmd.chars().collect();
    let mut pieces = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match quote {
            Some(q) => {
                cur.push(c);
                if c == '\\' && q == '"' && i + 1 < chars.len() {
                    i += 1;
                    cur.push(chars[i]);
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '\\' if i + 1 < chars.len() => {
                    cur.push(c);
                    i += 1;
                    cur.push(chars[i]);
                }
                '\'' | '"' => {
                    quote = Some(c);
                    cur.push(c);
                }
                '&' if matches!(chars.get(i.wrapping_sub(1)), Some('>' | '<')) && i > 0 => cur.push(c),
                '&' if chars.get(i + 1) == Some(&'>') => cur.push(c),
                '&' | '|' | ';' | '\n' => {
                    pieces.push(std::mem::take(&mut cur));
                    if matches!((c, chars.get(i + 1)), ('&', Some('&')) | ('|', Some('|'))) {
                        i += 1;
                    }
                }
                _ => cur.push(c),
            },
        }
        i += 1;
    }
    pieces.push(cur);
    pieces
}

pub fn is_assignment(word: &str) -> bool {
    match word.split_once('=') {
        Some((name, _)) => {
            !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        None => false,
    }
}

const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];
const MAX_SHELL_DEPTH: usize = 3;

/// Drops leading assignments and prefix words (`sudo`, `env -i`, `timeout 60`, `nohup` …)
/// so the real command is first. `timeout`'s duration and the options of `env`/`timeout`
/// go with them.
fn strip_prefixes(words: &mut Vec<String>) {
    loop {
        let skip = words.iter().take_while(|w| is_assignment(w) || PREFIX_WORDS.contains(&basename(w))).count();
        let had_env = words[..skip].last().is_some_and(|w| basename(w) == "env");
        words.drain(..skip);
        let first = words.first().map(|w| basename(w).to_string());
        match first.as_deref() {
            Some("nohup") => {
                words.remove(0);
            }
            Some("timeout") => {
                words.remove(0);
                drop_options(words, &["-s", "-k", "--signal", "--kill-after"]);
                if !words.is_empty() {
                    words.remove(0); // the duration
                }
            }
            _ if had_env => {
                drop_options(words, &["-u", "-C", "--unset", "--chdir"]);
                // `env -S 'git push'`: the value is the command itself, not an option argument.
                if words.first().is_some_and(|w| w == "-S" || w == "--split-string") && words.len() > 1 {
                    let value = words.remove(1);
                    words.remove(0);
                    let mut cmd = shell_words::split(&value).unwrap_or_else(|_| value.split_whitespace().map(str::to_string).collect());
                    cmd.append(words);
                    *words = cmd;
                    continue;
                }
            }
            _ => return,
        }
        if words.is_empty() {
            return;
        }
    }
}

/// Removes leading `-x` / `--x[=v]` words; the ones in `with_value` also take the next word.
fn drop_options(words: &mut Vec<String>, with_value: &[&str]) {
    while words.first().is_some_and(|w| w.starts_with('-') && w != "--") {
        let w = words.remove(0);
        if with_value.contains(&w.as_str()) && !words.is_empty() {
            words.remove(0);
        }
    }
}

/// The command string of `bash -c '<cmd>'` (also `-lc`, `-ec` …).
pub fn shell_dash_c(words: &[String]) -> Option<&str> {
    if !SHELLS.contains(&basename(words.first()?)) {
        return None;
    }
    let i = words[1..].iter().position(|w| w.len() > 1 && w.starts_with('-') && !w.starts_with("--") && w.contains('c'))? + 1;
    words.get(i + 1).map(String::as_str)
}

/// Command segments of `cmd`. Prefix words and `bash -c '<cmd>'` are looked through
/// (`$(...)` and backticks are not: a known gap).
pub fn segments(cmd: &str) -> Vec<Vec<String>> {
    segments_at(cmd, 0)
}

fn segments_at(cmd: &str, depth: usize) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for mut words in raw_segments(cmd) {
        strip_prefixes(&mut words);
        if words.is_empty() {
            continue;
        }
        if depth < MAX_SHELL_DEPTH {
            if let Some(inner) = shell_dash_c(&words) {
                out.extend(segments_at(inner, depth + 1));
                continue;
            }
        }
        out.push(words);
    }
    out
}

/// Command segments of `cmd` as typed: split at the separators, words split like a shell, but
/// no prefix word, assignment or `bash -c` is looked through.
pub fn raw_segments(cmd: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    // A backslash-newline is a line continuation: `git \` + newline + `push` is `git push`.
    let joined = cmd.replace("\\\r\n", "").replace("\\\n", "");
    for piece in split_pieces(&joined) {
        let piece = piece.trim().trim_start_matches(['(', '{']).trim();
        let piece = if piece.ends_with(')') && !piece.contains(['"', '\'']) { piece.trim_end_matches(')') } else { piece };
        let mut words = shell_words::split(piece)
            .unwrap_or_else(|_| piece.split_whitespace().map(str::to_string).collect());
        // `if x; then git push; fi`: the keyword is not the command.
        // (and `then (git push)`: a glued opening bracket goes too).
        while let Some(w) = words.first() {
            if CONTROL_WORDS.contains(&w.as_str()) {
                words.remove(0);
            } else if w.len() > 1 && w.starts_with(['(', '{']) {
                let t = w.trim_start_matches(['(', '{']).to_string();
                if t.is_empty() {
                    words.remove(0);
                } else {
                    words[0] = t;
                }
            } else {
                break;
            }
        }
        if !words.is_empty() {
            out.push(words);
        }
    }
    out
}

const CONTROL_WORDS: &[&str] = &["if", "then", "else", "elif", "do", "while", "until", "!", "{", "(", "time"];

/// Bodies of `$(...)`, `<(...)`, `>(...)` and backticks in `cmd`, nested ones included. Text in
/// single quotes is literal and skipped. An unclosed body runs to the end of the text.
pub fn substitutions(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    collect_substitutions(cmd, 0, &mut out);
    out
}

const MAX_SUBST_DEPTH: usize = 4;

fn collect_substitutions(cmd: &str, depth: usize, out: &mut Vec<String>) {
    if depth >= MAX_SUBST_DEPTH {
        return;
    }
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    let mut single = false;
    while i < chars.len() {
        let c = chars[i];
        if single {
            single = c != '\'';
            i += 1;
            continue;
        }
        match c {
            '\\' => i += 1,
            '\'' => single = true,
            '`' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '`' {
                    j += if chars[j] == '\\' { 2 } else { 1 };
                }
                let body: String = chars[i + 1..j.min(chars.len())].iter().collect();
                collect_substitutions(&body, depth + 1, out);
                out.push(body);
                i = j;
            }
            '(' if i > 0 && matches!(chars[i - 1], '$' | '<' | '>') => {
                let (mut j, mut level, mut q) = (i + 1, 1, None::<char>);
                while j < chars.len() {
                    let d = chars[j];
                    match q {
                        Some(qc) => {
                            if d == '\\' && qc == '"' {
                                j += 1;
                            } else if d == qc {
                                q = None;
                            }
                        }
                        None => match d {
                            '\\' => j += 1,
                            '\'' | '"' => q = Some(d),
                            '(' => level += 1,
                            ')' => {
                                level -= 1;
                                if level == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        },
                    }
                    j += 1;
                }
                let body: String = chars[i + 1..j.min(chars.len())].iter().collect();
                collect_substitutions(&body, depth + 1, out);
                out.push(body);
                i = j;
            }
            _ => {}
        }
        i += 1;
    }
}

/// Splits the leading `VAR=value` words off a segment: `(assignments, rest)`.
pub fn strip_prefix(words: &[String]) -> (Vec<String>, Vec<String>) {
    let n = words.iter().take_while(|w| is_assignment(w)).count();
    (words[..n].to_vec(), words[n..].to_vec())
}

/// The gate of `adinverse-studio-cli heavy [--gate g] -- cmd` (default `heavy`); `None` when
/// the segment is not such a wrapper.
pub fn wrapped_gate(seg: &[String]) -> Option<String> {
    if !WRAPPERS.contains(&basename(seg.first()?)) || seg.get(1)? != "heavy" {
        return None;
    }
    let mut gate = "heavy".to_string();
    let mut it = seg[2..].iter().take_while(|w| *w != "--");
    while let Some(w) = it.next() {
        if let Some(g) = w.strip_prefix("--gate=") {
            gate = g.to_string();
        } else if w == "--gate" {
            if let Some(g) = it.next() {
                gate = g.clone();
            }
        }
    }
    Some(gate)
}

/// The command a wrapper runs (words after `--`), or the segment itself.
fn inner(seg: &[String]) -> &[String] {
    if wrapped_gate(seg).is_some() {
        if let Some(p) = seg.iter().position(|w| w == "--") {
            return &seg[p + 1..];
        }
        return &[];
    }
    seg
}

/// Pattern words (split on spaces) are a word prefix of `seg`; the first word compares by basename.
pub fn matches(seg: &[String], pattern: &str) -> bool {
    let pat: Vec<&str> = pattern.split_whitespace().collect();
    if pat.is_empty() || pat.len() > seg.len() {
        return false;
    }
    pat.iter().zip(seg).enumerate().all(|(i, (p, w))| {
        if i == 0 { basename(p) == basename(w) } else { p == w }
    })
}

pub fn evaluate(rules: &[&dyn HookRule], input: &HookInput) -> Verdict {
    for seg in segments(&input.command) {
        for rule in rules {
            if let Some(Verdict::Deny(t)) = rule.check(&seg, input) {
                return Verdict::Deny(t);
            }
        }
    }
    Verdict::Allow
}

pub struct HeavyRule {
    pub patterns: Vec<String>,
}

impl HookRule for HeavyRule {
    fn check(&self, seg: &[String], _input: &HookInput) -> Option<Verdict> {
        if wrapped_gate(seg).is_some() || !self.patterns.iter().any(|p| matches(seg, p)) {
            return None;
        }
        Some(Verdict::Deny(format!(
            "Perintah berat wajib lewat gate. Jalankan: adinverse-studio-cli heavy -- {}",
            shell_words::join(seg)
        )))
    }
}

pub struct BrowserRule {
    pub patterns: Vec<String>,
}

impl BrowserRule {
    /// Browser patterns (built-in plus project) as owned strings.
    pub fn with_builtin(project: &[String]) -> Self {
        let patterns = BUILTIN_BROWSER.iter().map(|s| s.to_string()).chain(project.iter().cloned()).collect();
        Self { patterns }
    }

    /// The command to gate, when `seg` is a browser command not already under `--gate browser`.
    fn gated<'a>(&self, seg: &'a [String]) -> Option<&'a [String]> {
        if wrapped_gate(seg).as_deref() == Some("browser") {
            return None;
        }
        let cmd = inner(seg);
        self.patterns.iter().any(|p| matches(cmd, p)).then_some(cmd)
    }
}

impl HookRule for BrowserRule {
    fn check(&self, seg: &[String], input: &HookInput) -> Option<Verdict> {
        let cmd = self.gated(seg)?;
        if input.holds_browser_lease == Some(true) {
            return None;
        }
        let cmd = shell_words::join(cmd);
        Some(Verdict::Deny(if input.holds_browser_lease.is_none() {
            format!("Browser butuh slot browser, dan Adinverse Studio belum berjalan. Buka aplikasinya, lalu jalankan: adinverse-studio-cli heavy --gate browser -- {cmd}")
        } else {
            format!("Browser wajib lewat gate browser: panggil acquire_slot {{gate:\"browser\"}} dulu (lepas dengan release_slot), atau jalankan: adinverse-studio-cli heavy --gate browser -- {cmd}")
        }))
    }
}

/// True when some segment of `cmd` is a browser command not wrapped in `--gate browser`, so the
/// hook must ask the GUI whether the pane holds a browser lease.
pub fn needs_browser_lease(cmd: &str, patterns: &[String]) -> bool {
    let rule = BrowserRule { patterns: patterns.to_vec() };
    segments(cmd).iter().any(|s| rule.gated(s).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heavy(pats: &[&str]) -> HeavyRule {
        HeavyRule { patterns: pats.iter().map(|s| s.to_string()).collect() }
    }
    fn browser(lease: Option<bool>, cmd: &str) -> Verdict {
        let input = HookInput { command: cmd.into(), holds_browser_lease: lease };
        let rule = BrowserRule { patterns: BUILTIN_BROWSER.iter().map(|s| s.to_string()).collect() };
        evaluate(&[&rule], &input)
    }
    fn run_heavy(pats: &[&str], cmd: &str) -> Verdict {
        let input = HookInput { command: cmd.into(), holds_browser_lease: None };
        evaluate(&[&heavy(pats)], &input)
    }
    fn deny_text(v: Verdict) -> String {
        match v {
            Verdict::Deny(t) => t,
            Verdict::Allow => panic!("diharapkan Deny"),
        }
    }

    #[test]
    fn compound_commands() {
        let t = deny_text(run_heavy(&["pnpm exec vitest"], "cd web && FOO=1 pnpm exec vitest run x"));
        assert!(t.contains("adinverse-studio-cli heavy -- pnpm exec vitest run x"), "{t}");
        assert_eq!(run_heavy(&["pnpm exec vitest"], r#"echo "pnpm exec vitest""#), Verdict::Allow);
        assert!(matches!(run_heavy(&["cargo test"], "ls | grep x; cargo test"), Verdict::Deny(_)));
    }

    #[test]
    fn segments_split_and_strip() {
        let s = segments("cd web && sudo env FOO=1 time pnpm test 2>&1 | tee out.txt\nls & echo 'a && b'");
        let words: Vec<String> = s.iter().map(|w| w.join(" ")).collect();
        assert_eq!(words, ["cd web", "pnpm test 2>&1", "tee out.txt", "ls", "echo a && b"]);
        assert_eq!(segments("echo 'unterminated"), vec![vec!["echo".to_string(), "'unterminated".to_string()]]);
    }

    #[test]
    fn raw_segments_keep_prefixes() {
        let raw: Vec<String> = raw_segments("FOO=1 sudo env BAR=2 ls | tee x && bash -c 'ls'").iter().map(|w| w.join(" ")).collect();
        assert_eq!(raw, ["FOO=1 sudo env BAR=2 ls", "tee x", "bash -c ls"]);
        let (assign, rest) = strip_prefix(&["A=1".to_string(), "B=2".to_string(), "make".to_string(), "C=3".to_string()]);
        assert_eq!((assign, rest), (vec!["A=1".to_string(), "B=2".to_string()], vec!["make".to_string(), "C=3".to_string()]));
        assert_eq!(segments("FOO=1 ls"), vec![vec!["ls".to_string()]]);
    }

    #[test]
    fn wrappers_are_stripped_before_matching() {
        let h = &["cargo test", "pnpm exec vitest"];
        for cmd in [
            "timeout 60 cargo test",
            "timeout -s KILL 60 cargo test",
            "timeout --signal=KILL -k 5 1m cargo test",
            "nohup cargo test &",
            "env -i cargo test",
            "env -i FOO=1 cargo test",
            "env -u HOME cargo test",
            "nohup timeout 5 env -i cargo test",
        ] {
            let t = deny_text(run_heavy(h, cmd));
            assert!(t.contains("adinverse-studio-cli heavy -- cargo test"), "{cmd}: {t}");
        }
        assert_eq!(run_heavy(h, "timeout 60 ls"), Verdict::Allow);
        assert_eq!(run_heavy(h, "nohup adinverse-studio-cli heavy -- cargo test"), Verdict::Allow);
    }

    #[test]
    fn shell_dash_c_is_unwrapped() {
        let h = &["cargo test"];
        for cmd in [
            "bash -c 'cargo test'",
            "sh -c \"cd x && cargo test\"",
            "bash -lc 'cargo test'",
            "/bin/bash -c 'timeout 5 cargo test'",
            "bash -c \"bash -c 'cargo test'\"",
        ] {
            assert!(matches!(run_heavy(h, cmd), Verdict::Deny(_)), "{cmd}");
        }
        assert_eq!(run_heavy(h, "bash -c 'echo hi'"), Verdict::Allow);
        assert_eq!(run_heavy(h, "bash script.sh"), Verdict::Allow);
        assert_eq!(run_heavy(h, "bash -c 'adinverse-studio-cli heavy -- cargo test'"), Verdict::Allow);
        assert!(needs_browser_lease("bash -c 'playwright test'", &["playwright".to_string()]));
    }

    /// Known limitation, kept documented: command substitution is not looked into.
    #[test]
    fn command_substitution_is_a_known_gap() {
        assert_eq!(run_heavy(&["cargo test"], "echo $(cargo test)"), Verdict::Allow);
    }

    #[test]
    fn wrapped_is_allowed() {
        let h = &["pnpm exec vitest", "cargo test"];
        assert_eq!(run_heavy(h, "adinverse-studio-cli heavy -- pnpm exec vitest run"), Verdict::Allow);
        assert_eq!(run_heavy(h, "/usr/bin/herdr-shell-cli heavy --expect 2000 -- cargo test"), Verdict::Allow);
        assert_eq!(browser(None, "adinverse-studio-cli heavy -- npx playwright test").clone_kind(), "deny");
        assert_eq!(browser(None, "adinverse-studio-cli heavy --gate browser -- npx playwright test"), Verdict::Allow);
        assert_eq!(browser(None, "adinverse-studio-cli heavy --gate=browser -- npx playwright test"), Verdict::Allow);
        let seg: Vec<String> = ["adinverse-studio-cli.exe", "heavy", "--", "x"].map(String::from).into();
        assert_eq!(wrapped_gate(&seg).as_deref(), Some("heavy"));
    }

    #[test]
    fn browser_lease() {
        assert_eq!(browser(Some(true), "playwright-cli open http://localhost:3000"), Verdict::Allow);
        assert!(deny_text(browser(Some(false), "playwright-cli open http://localhost:3000")).contains("acquire_slot"));
        assert!(deny_text(browser(None, "playwright-cli open x")).contains("belum berjalan"));
        assert!(matches!(browser(Some(false), "/opt/bin/chromium --headless"), Verdict::Deny(_)));
        assert_eq!(browser(Some(false), "which chromium"), Verdict::Allow);
    }

    #[test]
    fn empty_pattern_never_matches() {
        assert_eq!(run_heavy(&[""], "ls"), Verdict::Allow);
        assert!(needs_browser_lease("cd x && playwright test", &["playwright".to_string()]));
        assert!(!needs_browser_lease("adinverse-studio-cli heavy --gate browser -- playwright test", &["playwright".to_string()]));
    }

    trait Kind {
        fn clone_kind(&self) -> &'static str;
    }
    impl Kind for Verdict {
        fn clone_kind(&self) -> &'static str {
            if matches!(self, Verdict::Deny(_)) { "deny" } else { "allow" }
        }
    }
}
