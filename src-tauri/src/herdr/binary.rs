use super::error::HerdrError;
use portable_pty::CommandBuilder;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct HerdrBin {
    pub path: PathBuf,
    pub shell: PathBuf,
}

#[cfg(windows)]
pub fn resolve_bin() -> Result<HerdrBin, HerdrError> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("where.exe");
    cmd.arg("herdr").creation_flags(0x0800_0000);
    let out = cmd.output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty());
    let path = match first {
        Some(p) => PathBuf::from(p),
        // Installed after the app started: the user PATH in the registry has it, ours not yet.
        None => fresh_path_lookup()
            .ok_or_else(|| HerdrError::NotFound("herdr tidak ditemukan di PATH".into()))?,
    };
    Ok(HerdrBin { shell: path.clone(), path })
}

/// Looks herdr up with the PATH currently stored for the user and the machine.
#[cfg(windows)]
fn fresh_path_lookup() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const SCRIPT: &str = "$env:Path = [Environment]::GetEnvironmentVariable('Path','User') + ';' + \
        [Environment]::GetEnvironmentVariable('Path','Machine'); \
        (Get-Command herdr -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source";
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .stdin(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(PathBuf::from)
}

#[cfg(not(windows))]
pub fn resolve_bin() -> Result<HerdrBin, HerdrError> {
    let shell = std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/bin/sh"));
    let out = std::process::Command::new(&shell)
        .args(["-lic", "whence -p herdr 2>/dev/null || type -P herdr 2>/dev/null"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    if let Ok(out) = out {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().rev().map(str::trim).find(|l| l.starts_with('/')) {
            return Ok(HerdrBin { path: PathBuf::from(line), shell });
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".local/bin/herdr");
        if p.exists() {
            return Ok(HerdrBin { path: p, shell });
        }
    }
    Err(HerdrError::NotFound("herdr tidak ditemukan di PATH login shell".into()))
}

/// Versi dari keluaran `herdr --version` (`herdr 0.8.0`).
pub fn parse_herdr_version(out: &str) -> Option<&str> {
    let mut it = out.split_whitespace();
    (it.next()? == "herdr").then(|| it.next()).flatten()
}

/// Menjalankan `herdr --version` (batas 2 detik); `None` bila binary hilang atau gagal.
pub fn herdr_version() -> Option<String> {
    use std::io::Read;
    use std::time::{Duration, Instant};
    let bin = resolve_bin().ok()?;
    let mut child = std::process::Command::new(&bin.path)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait().ok()? {
            Some(st) if st.success() => break,
            Some(_) => return None,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut text = String::new();
    child.stdout.take()?.read_to_string(&mut text).ok()?;
    parse_herdr_version(&text).map(str::to_owned)
}

impl HerdrBin {
    pub fn login_command(&self, args: &[&str], cwd: &Path) -> CommandBuilder {
        #[cfg(windows)]
        let mut cmd = {
            let mut c = CommandBuilder::new(&self.path);
            for a in args {
                c.arg(a);
            }
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut line = String::from("exec ");
            line.push_str(&shell_words::quote(&self.path.to_string_lossy()));
            for a in args {
                line.push(' ');
                line.push_str(&shell_words::quote(a));
            }
            let mut c = CommandBuilder::new(&self.shell);
            c.arg("-lic");
            c.arg(line);
            c
        };
        cmd.cwd(cwd);
        // The client draws into xterm.js, whatever terminal launched the app.
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("HERDR_") {
                cmd.env_remove(k);
            }
        }
        cmd
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn parses_version_line() {
        assert_eq!(parse_herdr_version("herdr 0.8.0\n"), Some("0.8.0"));
        assert_eq!(parse_herdr_version("other 1.0"), None);
        assert_eq!(parse_herdr_version(""), None);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn login_command_quotes_and_sets_env() {
        let b = HerdrBin { path: "/x/herdr".into(), shell: "/bin/zsh".into() };
        // SAFETY: test-only; no other test reads HERDR_* concurrently.
        unsafe { std::env::set_var("HERDR_PANE_ID", "w1:p1") };
        let c = b.login_command(&["--session", "a b"], Path::new("/tmp"));
        assert_eq!(c.get_env("HERDR_PANE_ID"), None);
        assert_eq!(c.get_env("TERM"), Some(std::ffi::OsStr::new("xterm-256color")));
        let argv: Vec<String> =
            c.get_argv().iter().map(|s| s.to_string_lossy().into()).collect();
        assert_eq!(argv[..2], ["/bin/zsh", "-lic"]);
        assert_eq!(argv[2], "exec /x/herdr --session 'a b'");
    }
}
