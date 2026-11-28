use std::path::Path;

use serde_json::{json, Map, Value};

use super::install::{failed, item, read_small, FileAction, InstallItem, UNREADABLE};
use crate::mcp::agents::{backup_once, quote_path, write_atomic};

pub const HOOK_ARGS: &str = "hook pre-tool-use";
pub const HOOK_TIMEOUT_S: u64 = 10;
const FILE: &str = "settings.json";
/// Every tool that runs a shell command; the hook reads `tool_input.command` of each.
pub const MATCHER: &str = "Bash|Monitor|PowerShell";
const OLD_MATCHERS: &[&str] = &["Bash"];
const CLI_NAME: &str = "adinverse-studio-cli";

pub fn hook_command(cli: &Path) -> String {
    format!("{} {HOOK_ARGS}", quote_path(cli, cfg!(windows)))
}

/// First word (quotes removed) and the rest of a command line. Hand-split so Windows
/// backslash paths survive.
fn split_first(cmd: &str) -> (&str, &str) {
    let cmd = cmd.trim_start();
    match cmd.chars().next() {
        Some(q @ ('"' | '\'')) => match cmd[1..].find(q) {
            Some(end) => (&cmd[1..=end], &cmd[end + 2..]),
            None => (&cmd[1..], ""),
        },
        _ => match cmd.find(char::is_whitespace) {
            Some(i) => (&cmd[..i], &cmd[i..]),
            None => (cmd, ""),
        },
    }
}

pub fn is_our_command(cmd: &str) -> bool {
    let (first, rest) = split_first(cmd);
    let base = first.rsplit(['/', '\\']).next().unwrap_or(first);
    (base == CLI_NAME || base == format!("{CLI_NAME}.exe")) && rest.trim() == HOOK_ARGS
}

fn is_ours(entry: &Value) -> bool {
    entry.get("command").and_then(Value::as_str).is_some_and(is_our_command)
}

fn hook_entry(cli: &Path) -> Value {
    json!({ "type": "command", "command": hook_command(cli), "timeout": HOOK_TIMEOUT_S })
}

fn unreadable() -> String {
    UNREADABLE.to_string()
}

fn install_into(root: &mut Map<String, Value>, cli: &Path) -> Result<bool, String> {
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(unreadable)?;
    let groups = hooks.entry("PreToolUse").or_insert_with(|| json!([]));
    let groups = groups.as_array_mut().ok_or_else(unreadable)?;
    let want = hook_entry(cli);
    // Entries installed under an older, narrower matcher move to the current one.
    let mut migrated = false;
    groups.retain_mut(|g| {
        if !g.get("matcher").and_then(Value::as_str).is_some_and(|m| OLD_MATCHERS.contains(&m)) {
            return true;
        }
        let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
        let before = list.len();
        list.retain(|e| !is_ours(e));
        if list.len() == before {
            return true;
        }
        migrated = true;
        !list.is_empty()
    });
    for group in groups.iter_mut() {
        if group.get("matcher").and_then(Value::as_str) != Some(MATCHER) {
            continue;
        }
        let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else { continue };
        if let Some(e) = list.iter_mut().find(|e| is_ours(e)) {
            if *e == want {
                return Ok(migrated);
            }
            *e = want;
            return Ok(true);
        }
    }
    groups.push(json!({ "matcher": MATCHER, "hooks": [want] }));
    Ok(true)
}

fn remove_from(root: &mut Map<String, Value>) -> Result<bool, String> {
    let Some(hooks) = root.get_mut("hooks") else { return Ok(false) };
    let hooks = hooks.as_object_mut().ok_or_else(unreadable)?;
    let Some(groups) = hooks.get_mut("PreToolUse") else { return Ok(false) };
    let groups = groups.as_array_mut().ok_or_else(unreadable)?;
    let mut changed = false;
    groups.retain_mut(|g| {
        let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
        let before = list.len();
        list.retain(|e| !is_ours(e));
        if list.len() == before {
            return true;
        }
        changed = true;
        !list.is_empty()
    });
    if groups.is_empty() {
        hooks.remove("PreToolUse");
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
    Ok(changed)
}

/// `None` = nothing to change.
pub fn edited_settings(text: &str, cli: &Path, install: bool) -> Result<Option<String>, String> {
    let mut doc: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(text).map_err(|_| unreadable())?
    };
    let root = doc.as_object_mut().ok_or_else(unreadable)?;
    let changed = if install { install_into(root, cli)? } else { remove_from(root)? };
    if !changed {
        return Ok(None);
    }
    let mut out = serde_json::to_string_pretty(&doc).map_err(|_| unreadable())?;
    out.push('\n');
    Ok(Some(out))
}

pub fn apply_hook(dir: &Path, cli: &Path, install: bool) -> InstallItem {
    let path = dir.join(FILE);
    let old = match read_small(&path) {
        Ok(o) => o,
        Err(()) => return failed(dir, FILE, UNREADABLE),
    };
    let new = match edited_settings(old.as_deref().unwrap_or(""), cli, install) {
        Ok(Some(n)) => n,
        Ok(None) => return item(dir, FILE, FileAction::Unchanged, None),
        Err(e) => return failed(dir, FILE, &e),
    };
    if old.is_some()
        && let Err(e) = backup_once(&path)
    {
        return failed(dir, FILE, &e);
    }
    match write_atomic(&path, new.as_bytes()) {
        Ok(()) if install => item(dir, FILE, FileAction::Written, None),
        Ok(()) => item(dir, FILE, FileAction::Removed, None),
        Err(e) => failed(dir, FILE, &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cli() -> PathBuf {
        PathBuf::from("/usr/bin/adinverse-studio-cli")
    }

    fn val(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn adds_hook_to_empty_and_is_idempotent() {
        let out = edited_settings("", &cli(), true).unwrap().unwrap();
        let v = val(&out);
        let groups = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["matcher"], "Bash|Monitor|PowerShell");
        assert_eq!(groups[0]["hooks"][0]["command"], "/usr/bin/adinverse-studio-cli hook pre-tool-use");
        assert_eq!(groups[0]["hooks"][0]["timeout"], 10);
        assert_eq!(edited_settings(&out, &cli(), true).unwrap(), None);
        assert_eq!(edited_settings("", &cli(), false).unwrap(), None);
    }

    #[test]
    fn keeps_foreign_hooks() {
        let start = r#"{
  "theme": "dark",
  "hooks": {
    "PreToolUse": [
      {"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt.sh"}]},
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "my-guard.sh"}]}
    ],
    "Stop": []
  },
  "model": "x"
}"#;
        let norm = serde_json::to_string_pretty(&val(start)).unwrap() + "\n";
        let on = edited_settings(start, &cli(), true).unwrap().unwrap();
        let v = val(&on);
        let g = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(g.len(), 3);
        assert_eq!(g[0]["matcher"], "Edit");
        assert_eq!(g[1]["hooks"][0]["command"], "my-guard.sh");
        assert_eq!(g[2]["hooks"][0]["timeout"], 10);
        let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["theme", "hooks", "model"]);
        let off = edited_settings(&on, &cli(), false).unwrap().unwrap();
        assert_eq!(off, norm);
    }

    /// I3: an entry installed under the old `Bash` matcher moves to the wider one; foreign hooks stay.
    #[test]
    fn old_bash_matcher_migrates() {
        let start = r#"{"hooks":{"PreToolUse":[
          {"matcher":"Bash","hooks":[{"type":"command","command":"/usr/bin/adinverse-studio-cli hook pre-tool-use","timeout":10},{"type":"command","command":"my-guard.sh"}]}
        ]}}"#;
        let out = edited_settings(start, &cli(), true).unwrap().unwrap();
        let v = val(&out);
        let g = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0]["matcher"], "Bash");
        assert_eq!(g[0]["hooks"].as_array().unwrap().len(), 1);
        assert_eq!(g[0]["hooks"][0]["command"], "my-guard.sh");
        assert_eq!(g[1]["matcher"], "Bash|Monitor|PowerShell");
        assert_eq!(g[1]["hooks"][0]["command"], "/usr/bin/adinverse-studio-cli hook pre-tool-use");
        assert_eq!(edited_settings(&out, &cli(), true).unwrap(), None);
        // Alone in its old group: the group goes, no duplicate stays.
        let solo = r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"/usr/bin/adinverse-studio-cli hook pre-tool-use","timeout":10}]}]}}"#;
        let v = val(&edited_settings(solo, &cli(), true).unwrap().unwrap());
        let g = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0]["matcher"], "Bash|Monitor|PowerShell");
    }

    #[test]
    fn remove_drops_empty_containers() {
        let on = edited_settings(r#"{"a":1}"#, &cli(), true).unwrap().unwrap();
        let off = edited_settings(&on, &cli(), false).unwrap().unwrap();
        assert_eq!(val(&off), val(r#"{"a":1}"#));
    }

    #[test]
    fn updates_moved_cli() {
        let on = edited_settings("", Path::new("/old/adinverse-studio-cli"), true).unwrap().unwrap();
        let moved = edited_settings(&on, Path::new("/new/adinverse-studio-cli"), true).unwrap().unwrap();
        let v = val(&moved);
        let g = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0]["hooks"].as_array().unwrap().len(), 1);
        assert_eq!(g[0]["hooks"][0]["command"], "/new/adinverse-studio-cli hook pre-tool-use");
    }

    #[test]
    fn is_our_command_cases() {
        assert!(is_our_command("/usr/bin/adinverse-studio-cli hook pre-tool-use"));
        assert!(is_our_command("'/opt/a b/adinverse-studio-cli' hook pre-tool-use"));
        assert!(is_our_command("\"C:\\Program Files\\x\\adinverse-studio-cli.exe\" hook pre-tool-use"));
        assert!(!is_our_command("adinverse-studio-cli heavy -- x"));
        assert!(!is_our_command("other hook pre-tool-use"));
        assert!(!is_our_command("adinverse-studio-cli hook pre-tool-use extra"));
    }

    #[test]
    fn unreadable_settings_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("settings.json");
        std::fs::write(&f, "{bad").unwrap();
        let r = apply_hook(d.path(), &cli(), true);
        assert_eq!(r.action, FileAction::Failed);
        assert_eq!(r.message.as_deref(), Some("Konfigurasi tidak bisa dibaca — ubah manual"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{bad");
        assert!(!d.path().join("settings.json.adinverse-studio.bak").exists());
        let wrong = edited_settings("[]", &cli(), true);
        assert_eq!(wrong, Err(UNREADABLE.to_string()));
    }

    #[test]
    fn apply_backs_up_once_and_removes() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("settings.json");
        std::fs::write(&f, "{\"a\": 1}").unwrap();
        assert_eq!(apply_hook(d.path(), &cli(), true).action, FileAction::Written);
        assert_eq!(apply_hook(d.path(), &cli(), true).action, FileAction::Unchanged);
        let bak = d.path().join("settings.json.adinverse-studio.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{\"a\": 1}");
        assert_eq!(apply_hook(d.path(), &cli(), false).action, FileAction::Removed);
        assert_eq!(val(&std::fs::read_to_string(&f).unwrap()), val("{\"a\":1}"));
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{\"a\": 1}");
    }
}
