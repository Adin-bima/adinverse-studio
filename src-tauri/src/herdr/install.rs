//! Installs herdr with its official installer when it is missing, so the app works right
//! after installation. The installer puts herdr where `herdr update` expects it.

use std::process::{Command, Output};

/// Official installer for Linux and macOS (installs to `~/.local/bin/herdr`). The script is
/// saved first, so a failed download fails the install instead of running an empty script.
#[cfg(not(windows))]
const UNIX_SCRIPT: &str = r#"set -e
t="$(mktemp)"
trap 'rm -f "$t"' EXIT
curl -fsSL --retry 3 --connect-timeout 10 https://herdr.dev/install.sh -o "$t"
sh "$t""#;

/// Official installer for Windows (versioned release under `%USERPROFILE%\.herdr`, added to the
/// user PATH).
#[cfg(windows)]
const WINDOWS_SCRIPT: &str = "irm https://herdr.dev/install.ps1 | iex";

/// Lines of installer output kept in the error message.
const TAIL_LINES: usize = 12;

/// Runs the official installer and waits for it. Blocking.
pub fn install() -> Result<(), String> {
    let out = command().output().map_err(|e| format!("installer herdr tidak bisa dijalankan: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("pemasangan herdr gagal ({}):\n{}", out.status, tail(&out, TAIL_LINES)))
}

#[cfg(not(windows))]
fn command() -> Command {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", UNIX_SCRIPT]).stdin(std::process::Stdio::null());
    c
}

#[cfg(windows)]
fn command() -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", WINDOWS_SCRIPT])
        .stdin(std::process::Stdio::null())
        .creation_flags(0x0800_0000);
    c
}

/// Last `n` non-empty lines of stdout and stderr, without terminal color codes.
fn tail(out: &Output, n: usize) -> String {
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<String> =
        text.lines().map(strip_ansi).filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI sequence: ESC [ params final-byte
            if chars.next() == Some('[') {
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_color_codes() {
        assert_eq!(strip_ansi("  \u{1b}[31m✗\u{1b}[0m download failed"), "  ✗ download failed");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[cfg(unix)]
    #[test]
    fn tail_keeps_last_non_empty_lines() {
        use std::os::unix::process::ExitStatusExt;
        let out = Output {
            status: std::process::ExitStatus::from_raw(256),
            stdout: b"a\n\nb\nc\n".to_vec(),
            stderr: b"\x1b[31merr\x1b[0m\n".to_vec(),
        };
        assert_eq!(tail(&out, 2), "c\nerr");
        assert_eq!(tail(&out, 10), "a\nb\nc\nerr");
    }
}
