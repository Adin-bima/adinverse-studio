use super::safe::resolve;
use std::path::{Path, PathBuf};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(20);

#[cfg(windows)]
const BIN: &str = "prettier.cmd";
#[cfg(not(windows))]
const BIN: &str = "prettier";

/// The project's own Prettier for `file`: the nearest `node_modules/.bin/prettier` from the
/// file's folder up to `root` (inclusive). Never one outside the root or a global install.
pub fn find(root: &Path, file: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let mut dir = file.parent()?;
    loop {
        let bin = dir.join("node_modules").join(".bin").join(BIN);
        if bin.is_file() {
            return Some(bin);
        }
        if dir == root {
            return None;
        }
        dir = dir.parent().filter(|p| p.starts_with(&root))?;
    }
}

/// Whether `rel` has a project Prettier to format it with.
pub fn available(root: &Path, rel: &str) -> bool {
    resolve(root, rel).ok().is_some_and(|p| find(root, &p).is_some())
}

/// Formats `text` as the file `rel` with the project's Prettier (its config and plugins),
/// run from the project folder. Returns the formatted text, or Prettier's message.
pub fn format(root: &Path, rel: &str, text: &str, env: &[(std::ffi::OsString, std::ffi::OsString)]) -> Result<String, String> {
    let path = resolve(root, rel).map_err(|e| e.to_string())?;
    let bin = find(root, &path).ok_or("Prettier tidak terpasang di project ini")?;
    // .../<project>/node_modules/.bin/prettier
    let project = bin.parent().and_then(Path::parent).and_then(Path::parent).ok_or("Prettier tidak ditemukan")?;
    let mut c = std::process::Command::new(&bin);
    c.arg("--stdin-filepath").arg(&path).current_dir(project);
    if !env.is_empty() {
        c.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
    }
    let r = crate::mcp::agents::run_bounded_with_input(c, Some(text.as_bytes().to_vec()), TIMEOUT).map_err(|e| match e {
        crate::mcp::agents::Bounded::Timeout => "Prettier tidak selesai dalam 20 detik".to_string(),
        crate::mcp::agents::Bounded::Spawn(e) => format!("Prettier gagal dijalankan: {e}"),
    })?;
    if r.code != Some(0) {
        let msg = String::from_utf8_lossy(&r.stderr).trim().to_string();
        return Err(if msg.is_empty() { "Prettier gagal".into() } else { first_lines(&msg, 8) });
    }
    String::from_utf8(r.stdout).map_err(|_| "keluaran Prettier bukan UTF-8".into())
}

fn first_lines(s: &str, n: usize) -> String {
    s.lines().take(n).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin_at(dir: &Path) -> PathBuf {
        let b = dir.join("node_modules/.bin");
        std::fs::create_dir_all(&b).unwrap();
        let p = b.join(BIN);
        std::fs::write(&p, "").unwrap();
        p
    }

    #[test]
    fn finds_nearest_prettier_up_to_root() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(root.join("pkg/src")).unwrap();
        std::fs::write(root.join("pkg/src/a.ts"), "").unwrap();
        assert_eq!(find(&root, &root.join("pkg/src/a.ts")), None);
        let top = bin_at(&root);
        assert_eq!(find(&root, &root.join("pkg/src/a.ts")), Some(top));
        let near = bin_at(&root.join("pkg"));
        assert_eq!(find(&root, &root.join("pkg/src/a.ts")), Some(near));
    }

    #[test]
    fn ignores_prettier_above_root() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().canonicalize().unwrap();
        bin_at(&base);
        let root = base.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.ts"), "").unwrap();
        assert_eq!(find(&root, &root.join("a.ts")), None);
        assert!(!available(&root, "a.ts"));
    }

    #[cfg(unix)]
    #[test]
    fn formats_through_stdin_and_reports_errors() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        std::fs::write(root.join("a.ts"), "").unwrap();
        let bin = bin_at(&root);
        // Stand-in Prettier: uppercases stdin; fails when the text says "bad".
        std::fs::write(&bin, "#!/bin/sh\nin=$(cat)\ncase \"$in\" in *bad*) echo 'SyntaxError: bad' >&2; exit 2;; esac\nprintf '%s' \"$in\" | tr a-z A-Z\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(format(&root, "a.ts", "let x", &[]).unwrap(), "LET X");
        assert_eq!(format(&root, "a.ts", "bad", &[]).unwrap_err(), "SyntaxError: bad");
    }
}
