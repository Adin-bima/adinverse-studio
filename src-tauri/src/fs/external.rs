//! Launching files in other programs. The path is always one argv element and never goes
//! through a shell; callers resolve it against an allowed root first.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
#[cfg(unix)]
use std::time::{Duration, Instant};

/// Editors that need a terminal; they cannot be started from a GUI.
const TERMINAL_EDITORS: &[&str] = &["vi", "vim", "nvim", "nano", "emacs", "hx", "micro", "pico", "ed", "ne", "joe", "less", "more"];

/// `$VISUAL`, then `$EDITOR`, split like a shell would (never run by one). `None` means
/// there is no usable GUI editor and the OS default application should be used.
pub fn editor_command(visual: Option<&str>, editor: Option<&str>) -> Option<Vec<String>> {
    let raw = [visual, editor].into_iter().flatten().find(|s| !s.trim().is_empty())?;
    let argv = shell_words::split(raw).ok().filter(|a| !a.is_empty())?;
    let prog = Path::new(&argv[0]).file_name()?.to_string_lossy().to_lowercase();
    let prog = prog.strip_suffix(".exe").unwrap_or(&prog);
    if TERMINAL_EDITORS.contains(&prog) {
        return None;
    }
    Some(argv)
}

/// Marks a helper process as detached from the GUI: no console window on Windows.
fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Drops the `\\?\` prefix `canonicalize` adds on Windows; other programs often reject it.
pub fn plain_path(p: &Path) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => std::path::PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// Parses `env -0` output into `VISUAL` and `EDITOR`.
pub fn parse_env0(out: &[u8]) -> (Option<String>, Option<String>) {
    let mut vars: HashMap<&[u8], &[u8]> = HashMap::new();
    for item in out.split(|b| *b == 0) {
        if let Some(i) = item.iter().position(|b| *b == b'=') {
            vars.insert(&item[..i], &item[i + 1..]);
        }
    }
    let get = |k: &[u8]| vars.get(k).map(|v| String::from_utf8_lossy(v).into_owned());
    (get(b"VISUAL"), get(b"EDITOR"))
}

static EDITOR_ENV: OnceLock<(Option<String>, Option<String>)> = OnceLock::new();

fn process_env() -> (Option<String>, Option<String>) {
    (std::env::var("VISUAL").ok(), std::env::var("EDITOR").ok())
}

/// Environment of the user's login shell (a GUI app does not inherit shell rc files).
#[cfg(unix)]
fn login_env() -> (Option<String>, Option<String>) {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut cmd = Command::new(shell);
    cmd.args(["-l", "-c", "env -0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return process_env() };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(3) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return process_env();
            }
        }
    }
    let mut out = Vec::new();
    if let Some(mut so) = child.stdout.take() {
        use std::io::Read;
        let _ = so.read_to_end(&mut out);
    }
    let (v, e) = parse_env0(&out);
    if v.is_none() && e.is_none() { process_env() } else { (v, e) }
}

#[cfg(not(unix))]
fn login_env() -> (Option<String>, Option<String>) {
    process_env()
}

pub const NO_EDITOR: &str = "Tidak ada editor GUI. Atur $VISUAL atau buka lewat file manager.";
pub const BLOCKED: &str = "File ini bisa dieksekusi; dibuka lewat file manager saja demi keamanan.";

/// Starts the user's GUI editor on `path`. Never falls back to the OS default application:
/// without a GUI editor (or if it cannot start) this is an error.
pub fn open_in_editor(path: &Path) -> Result<(), String> {
    // Read once, on first use (runs on a blocking thread), so startup spawns no login shell.
    let (v, e) = EDITOR_ENV.get_or_init(login_env);
    let argv = editor_command(v.as_deref(), e.as_deref()).ok_or_else(|| NO_EDITOR.to_string())?;
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).arg(path);
    quiet(&mut cmd);
    let mut child = cmd.spawn().map_err(|_| NO_EDITOR.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// The only file types handed to the OS default handler (document, image, audio, video).
const OPENABLE: &[&str] = &[
    "pdf", "txt", "md", "csv", "tsv", "rtf", "odt", "ods", "odp", "docx", "xlsx", "pptx", "png", "jpg", "jpeg", "gif", "webp",
    "bmp", "tif", "tiff", "heic", "ico", "mp3", "wav", "flac", "ogg", "m4a", "mp4", "mov", "mkv", "webm",
];

/// True unless `path` is a plain file of an allowlisted type. Judged on the canonical target
/// (a symlink `notes.txt -> evil.reg` is `.reg`), directories are always refused, and an exec
/// bit or a `#!` first line refuses even an allowlisted extension.
pub fn launch_blocked(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else { return true };
    let ok_ext = real
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| OPENABLE.contains(&e.as_str()));
    if !ok_ext {
        return true;
    }
    let Ok(meta) = std::fs::metadata(&real) else { return true };
    if !meta.is_file() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 != 0 {
            return true;
        }
    }
    let Ok(mut f) = std::fs::File::open(&real) else { return true };
    use std::io::Read;
    let mut head = [0u8; 2];
    f.read_exact(&mut head).is_ok() && &head == b"#!"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_choice() {
        assert_eq!(editor_command(Some("code --wait"), None), Some(vec!["code".into(), "--wait".into()]));
        assert_eq!(editor_command(Some("nvim"), Some("code")), None);
        assert_eq!(editor_command(None, None), None);
    }

    #[test]
    fn editor_falls_back_to_editor_var_and_splits_quotes() {
        assert_eq!(editor_command(Some("  "), Some("code")), Some(vec!["code".into()]));
        assert_eq!(
            editor_command(Some("'/opt/my ed/zed' -n"), None),
            Some(vec!["/opt/my ed/zed".into(), "-n".into()])
        );
        assert_eq!(editor_command(Some("/usr/bin/vim"), None), None);
        assert_eq!(editor_command(Some("emacs -nw"), None), None);
        assert_eq!(editor_command(Some("'unterminated"), None), None);
    }

    #[test]
    fn metacharacters_are_not_interpreted() {
        assert_eq!(
            editor_command(Some("code; rm x $(id)"), None),
            Some(vec!["code;".into(), "rm".into(), "x".into(), "$(id)".into()])
        );
    }

    #[test]
    fn plain_path_strips_verbatim_prefix() {
        assert_eq!(plain_path(Path::new(r"\\?\C:\a\b")), Path::new(r"C:\a\b"));
        assert_eq!(plain_path(Path::new(r"\\?\UNC\h\s")), Path::new(r"\\?\UNC\h\s"));
        assert_eq!(plain_path(Path::new("/a/b")), Path::new("/a/b"));
    }

    #[test]
    fn launch_blocked_classes() {
        let d = tempfile::tempdir().unwrap();
        let mk = |n: &str, c: &[u8]| {
            let p = d.path().join(n);
            std::fs::write(&p, c).unwrap();
            p
        };
        for n in [
            "a.pdf", "a.TXT", "a.md", "a.csv", "a.tsv", "a.rtf", "a.odt", "a.ods", "a.odp", "a.docx", "a.xlsx", "a.pptx", "a.png",
            "a.JPG", "a.jpeg", "a.gif", "a.webp", "a.bmp", "a.tif", "a.tiff", "a.heic", "a.ico", "a.mp3", "a.wav", "a.flac",
            "a.ogg", "a.m4a", "a.mp4", "a.mov", "a.mkv", "a.webm",
        ] {
            assert!(!launch_blocked(&mk(n, b"data")), "{n}");
        }
        for n in [
            "a.reg", "a.pyw", "a.fileloc", "a.deb", "a.application", "a.msix", "a.exe", "a.sh", "a.svg", "a.zip", "a.desktop",
            "noext", "a.lnk", "a.jar",
        ] {
            assert!(launch_blocked(&mk(n, b"data")), "{n}");
        }
        // U+212A (Kelvin sign) lowercases to ASCII "k"; it must not turn into ".mkv".
        assert!(launch_blocked(&mk("a.m\u{212A}v", b"data")));
        assert!(launch_blocked(&mk("hash.md", b"#!/bin/sh\n")));
        assert!(launch_blocked(&d.path().join("missing.pdf")));
        for n in ["X.app", "dir.workflow", "plain", "folder.pdf"] {
            let dir = d.path().join(n);
            std::fs::create_dir(&dir).unwrap();
            assert!(launch_blocked(&dir), "{n}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlink_to_blocked_target_is_blocked() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("evil.reg"), b"x").unwrap();
        std::os::unix::fs::symlink(d.path().join("evil.reg"), d.path().join("notes.txt")).unwrap();
        assert!(launch_blocked(&d.path().join("notes.txt")));
    }

    #[cfg(unix)]
    #[test]
    fn exec_bit_blocks() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.txt");
        std::fs::write(&p, b"%PDF").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(launch_blocked(&p));
    }

    #[test]
    fn editor_never_falls_back_when_none_configured() {
        assert_eq!(editor_command(Some("vim"), None), None);
        assert!(NO_EDITOR.contains("$VISUAL"));
    }

    #[test]
    fn env0_parsing() {
        let out = b"A=1\0VISUAL=code --wait\0EDITOR=a=b\0PATH=/x\0";
        assert_eq!(parse_env0(out), (Some("code --wait".into()), Some("a=b".into())));
        assert_eq!(parse_env0(b"A=1\0"), (None, None));
    }
}
