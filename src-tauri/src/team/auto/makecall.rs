//! Parser for team Makefile calls (`make -f ops/studio.mk push BRANCH=x`). Pure.

use crate::mcp::agents::quote_path;
use std::path::{Component, Path, PathBuf};

pub const DENY_VARS: &[&str] = &[
    "MAKEFLAGS", "MAKEFILES", "GNUMAKEFLAGS", "MFLAGS", "MAKEOVERRIDES", "MAKE", "SHELL", "MAKESHELL", "VPATH", "GPATH",
];

#[derive(Debug, PartialEq)]
pub struct MakeCall {
    pub makefile: PathBuf,
    pub target: String,
    pub args: Vec<String>,
}

fn valid_name(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|c| c.is_ascii_uppercase())
        && n.len() <= 32
        && c.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn valid_value(v: &str) -> bool {
    v.len() <= 200 && v.chars().all(|c| c.is_ascii_alphanumeric() || "._/:@+,-".contains(c))
}

pub fn validate_args(args: &[String]) -> Result<(), String> {
    if args.len() > 10 {
        return Err("Maks 10 argumen".into());
    }
    let mut seen: Vec<&str> = Vec::new();
    for a in args {
        let (n, v) = match a.split_once('=') {
            Some((n, v)) if valid_name(n) => (n, v),
            _ => return Err(format!("Argumen {a} harus NAMA=nilai (huruf besar)")),
        };
        if DENY_VARS.contains(&n) {
            return Err(format!("Variabel {n} tidak boleh diisi"));
        }
        if !valid_value(v) {
            return Err(format!(
                "Nilai {n} hanya boleh huruf, angka, . _ / : @ + , -; teks panjang lewat file (mis. BODY_FILE=<path>)"
            ));
        }
        if v.starts_with('-') {
            return Err(format!("Nilai {n} tidak boleh diawali '-' (bisa terbaca sebagai opsi perintah)"));
        }
        if n.ends_with("_FILE") && v.split('/').any(|p| p == "..") {
            return Err(format!("Nilai {n} tidak boleh memuat '..'"));
        }
        if seen.contains(&n) {
            return Err(format!("Variabel {n} diisi dua kali"));
        }
        seen.push(n);
    }
    Ok(())
}

fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c.as_os_str()),
        }
    }
    out
}

pub(crate) fn resolve(p: &Path, cwd: &Path) -> PathBuf {
    let abs = if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    std::fs::canonicalize(&abs).unwrap_or_else(|_| lexical(&abs))
}

/// `None` when the first word is not make/gmake. Options other than the accepted set are an
/// `Err` (the caller only uses it when the Makefile turns out to be the team Makefile).
pub fn parse_make(words: &[String], cwd: &Path) -> Option<Result<MakeCall, String>> {
    let first = words.first()?;
    let base = Path::new(first).file_name()?.to_string_lossy();
    if base != "make" && base != "gmake" {
        return None;
    }
    Some(parse_rest(&words[1..], cwd))
}

fn parse_rest(words: &[String], cwd: &Path) -> Result<MakeCall, String> {
    let mut file: Option<String> = None;
    let mut dir: Option<String> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut args: Vec<String> = Vec::new();
    let mut multi = false;
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let mut take = |slot: &mut Option<String>, v: String| {
            if slot.is_some() {
                multi = true;
            }
            *slot = Some(v);
        };
        let next = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            words.get(*i).cloned().ok_or_else(|| format!("Opsi make {w} tidak diizinkan untuk Makefile tim"))
        };
        match w {
            "-f" | "--file" | "--makefile" => {
                let v = next(&mut i)?;
                take(&mut file, v);
            }
            "-C" | "--directory" => {
                let v = next(&mut i)?;
                take(&mut dir, v);
            }
            "-s" | "--silent" | "--quiet" | "--no-print-directory" => {}
            _ if w.starts_with("--file=") => take(&mut file, w["--file=".len()..].to_string()),
            _ if w.starts_with("--makefile=") => take(&mut file, w["--makefile=".len()..].to_string()),
            _ if w.starts_with("--directory=") => take(&mut dir, w["--directory=".len()..].to_string()),
            _ if w.starts_with("-f") && !w.starts_with("--") && w.len() > 2 => take(&mut file, w[2..].to_string()),
            _ if w.starts_with("-C") && w.len() > 2 => take(&mut dir, w[2..].to_string()),
            _ if w.starts_with('-') => return Err(format!("Opsi make {w} tidak diizinkan untuk Makefile tim")),
            _ if w.contains('=') => args.push(w.to_string()),
            _ => targets.push(w.to_string()),
        }
        i += 1;
    }
    if multi {
        return Err("Satu Makefile per panggilan".into());
    }
    if targets.len() != 1 {
        return Err("Satu target per panggilan Makefile tim".into());
    }
    let eff = match &dir {
        Some(d) => resolve(Path::new(d), cwd),
        None => cwd.to_path_buf(),
    };
    let makefile = match file {
        Some(f) => resolve(Path::new(&f), &eff),
        None => ["GNUmakefile", "makefile", "Makefile"]
            .iter()
            .map(|n| eff.join(n))
            .find(|p| p.is_file())
            .map(|p| resolve(&p, &eff))
            .ok_or_else(|| "Makefile tidak ditemukan".to_string())?,
    };
    Ok(MakeCall { makefile, target: targets.remove(0), args })
}

pub fn command_for(makefile: &str, target: &str, args: &[String]) -> String {
    let mut s = format!("make -f {} {target}", quote_path(Path::new(makefile), cfg!(windows)));
    for a in args {
        s.push(' ');
        s.push_str(a);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap();
        fs::create_dir_all(d.join("ops")).unwrap();
        fs::write(d.join("ops/studio.mk"), "push:\n").unwrap();
        fs::write(d.join("Makefile"), "all:\n").unwrap();
        (t, d)
    }

    fn ok(words: &str, cwd: &Path) -> MakeCall {
        parse_make(&w(words), cwd).unwrap().unwrap()
    }

    fn err(words: &str, cwd: &Path) -> String {
        parse_make(&w(words), cwd).unwrap().unwrap_err()
    }

    /// I7: a value may not turn into an option of the recipe's command.
    #[test]
    fn values_cannot_start_with_dash_or_climb() {
        let a = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(validate_args(&a(&["BRANCH=--force"])).unwrap_err().contains("diawali '-'"));
        assert!(validate_args(&a(&["REMOTE=--mirror"])).is_err());
        assert!(validate_args(&a(&["BRANCH=-f"])).is_err());
        assert!(validate_args(&a(&["BODY_FILE=../../etc/passwd"])).unwrap_err().contains(".."));
        assert!(validate_args(&a(&["BODY_FILE=a/../b"])).is_err());
        assert!(validate_args(&a(&["BRANCH=fe-1", "BODY_FILE=notes/body.md", "TAG=v1.2-rc"])).is_ok());
    }

    #[test]
    fn parses_plain_forms() {
        let (_t, d) = repo();
        let mk = d.join("ops/studio.mk");
        assert_eq!(
            ok("make -f ops/studio.mk push BRANCH=fe-1", &d),
            MakeCall { makefile: mk.clone(), target: "push".into(), args: vec!["BRANCH=fe-1".into()] }
        );
        assert_eq!(ok("gmake --file=ops/studio.mk -s open-pr", &d).makefile, mk);
        assert_eq!(ok("make -C ops -f studio.mk push", &d).makefile, mk);
        assert_eq!(ok("make -fops/studio.mk push", &d).makefile, mk);
        assert_eq!(ok("make push", &d).makefile, d.join("Makefile"));
        assert!(parse_make(&w("ls -la"), &d).is_none());
    }

    #[test]
    fn rejects_injection_forms() {
        let (_t, d) = repo();
        assert!(err("make --eval=x:;id -f ops/studio.mk push", &d).contains("Opsi make --eval=x:;id tidak diizinkan"));
        assert!(err("make -e -f ops/studio.mk push", &d).contains("tidak diizinkan"));
        assert!(err("make -f ops/studio.mk push open-pr", &d).contains("Satu target"));
        assert!(err("make -f ops/studio.mk", &d).contains("Satu target"));
        assert_eq!(err("make -f a -f ops/studio.mk push", &d), "Satu Makefile per panggilan");
        assert_eq!(err("make -C ops -C . -f studio.mk push", &d), "Satu Makefile per panggilan");
    }

    #[test]
    fn validate_args_cases() {
        let a = |s: &str| validate_args(&[s.to_string()]);
        assert!(a("BRANCH=fe-1").is_ok());
        assert!(a("branch=x").is_err());
        assert_eq!(a("SHELL=/bin/sh").unwrap_err(), "Variabel SHELL tidak boleh diisi");
        assert!(a("BRANCH=$(shell id)").is_err());
        assert!(a("MSG=a b").is_err());
        assert_eq!(
            validate_args(&["BRANCH=x".into(), "BRANCH=y".into()]).unwrap_err(),
            "Variabel BRANCH diisi dua kali"
        );
        let many: Vec<String> = (0..11).map(|i| format!("V{i}=x")).collect();
        assert_eq!(validate_args(&many).unwrap_err(), "Maks 10 argumen");
    }

    #[cfg(unix)]
    #[test]
    fn symlink_resolves() {
        let (_t, d) = repo();
        std::os::unix::fs::symlink(d.join("ops/studio.mk"), d.join("x.mk")).unwrap();
        assert_eq!(ok("make -f x.mk push", &d).makefile, d.join("ops/studio.mk"));
    }

    #[test]
    fn command_quotes_path() {
        if cfg!(windows) {
            return;
        }
        assert_eq!(
            command_for("/a b/studio.mk", "push", &["BRANCH=fe-1".into()]),
            "make -f '/a b/studio.mk' push BRANCH=fe-1"
        );
    }
}
