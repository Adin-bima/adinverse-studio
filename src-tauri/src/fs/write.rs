use super::read::MAX_BYTES;
use super::safe::{FsError, resolve};
use std::io::Write;
use std::path::Path;

/// Why a save was refused; `Conflict` carries the text now on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    Fs(FsError),
    Conflict(String),
}

impl From<FsError> for WriteError {
    fn from(e: FsError) -> Self {
        WriteError::Fs(e)
    }
}

impl From<std::io::Error> for WriteError {
    fn from(e: std::io::Error) -> Self {
        WriteError::Fs(e.into())
    }
}

/// Line endings of `disk`: CRLF when its first line break is one. The editor works in LF.
fn uses_crlf(disk: &str) -> bool {
    disk.find('\n').is_some_and(|i| i > 0 && disk.as_bytes()[i - 1] == b'\r')
}

/// Text the editor shows for `disk` (CRLF folded to LF, as the viewer does).
fn as_editor(disk: &str) -> String {
    disk.replace("\r\n", "\n")
}

/// Saves `text` over an existing file inside `root`. `base` is the text the edit started from
/// (LF line endings); when the file no longer matches it, nothing is written and the current
/// text comes back as `Conflict`, unless `force`. The file keeps its line endings and
/// permissions, and is replaced by rename so a crash never leaves it half written.
pub fn write_file(root: &Path, rel: &str, text: &str, base: &str, force: bool) -> Result<(), WriteError> {
    // A symlink is saved through to its target, so the link itself stays a link.
    let path = resolve(root, rel)?.canonicalize()?;
    if !path.is_file() {
        return Err(FsError::NotFound.into());
    }
    if text.len() as u64 > MAX_BYTES {
        return Err(FsError::TooLarge.into());
    }
    let meta = std::fs::metadata(&path)?;
    if meta.len() > MAX_BYTES {
        return Err(FsError::TooLarge.into());
    }
    let disk_bytes = std::fs::read(&path)?;
    let disk = String::from_utf8(disk_bytes).map_err(|_| FsError::Io("file bukan teks UTF-8".into()))?;
    if !force && as_editor(&disk) != base {
        return Err(WriteError::Conflict(disk));
    }
    let out = if uses_crlf(&disk) { text.replace('\n', "\r\n") } else { text.to_string() };
    if out == disk {
        return Ok(());
    }
    let dir = path.parent().ok_or(FsError::NotFound)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.herdr-save-{}", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(out.as_bytes())?;
        f.sync_all()?;
        std::fs::set_permissions(&tmp, meta.permissions())?;
        std::fs::rename(&tmp, &path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(content: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.ts"), content).unwrap();
        (d, root)
    }

    #[cfg(unix)]
    #[test]
    fn saves_through_a_symlink_to_outside_and_keeps_the_link() {
        let (d, root) = setup("x");
        let target = d.path().join("outside.txt");
        std::fs::write(&target, "old\n").unwrap();
        std::os::unix::fs::symlink(&target, root.join("lnk")).unwrap();
        write_file(&root, "lnk", "new\n", "old\n", false).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new\n");
        assert!(root.join("lnk").symlink_metadata().unwrap().file_type().is_symlink());
        assert!(write_file(&root, "lnk/../a.ts", "n", "x", false).is_err());
    }

    #[test]
    fn saves_when_disk_matches_base() {
        let (_d, root) = setup("old\n");
        write_file(&root, "a.ts", "new\n", "old\n", false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.ts")).unwrap(), "new\n");
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left.len(), 1, "no temp file left: {left:?}");
    }

    #[test]
    fn refuses_when_disk_changed_unless_forced() {
        let (_d, root) = setup("agent wrote this\n");
        let err = write_file(&root, "a.ts", "mine\n", "old\n", false).unwrap_err();
        assert_eq!(err, WriteError::Conflict("agent wrote this\n".into()));
        assert_eq!(std::fs::read_to_string(root.join("a.ts")).unwrap(), "agent wrote this\n");
        write_file(&root, "a.ts", "mine\n", "old\n", true).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.ts")).unwrap(), "mine\n");
    }

    #[test]
    fn keeps_crlf_line_endings() {
        let (_d, root) = setup("a\r\nb\r\n");
        write_file(&root, "a.ts", "a\nc\n", "a\nb\n", false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.ts")).unwrap(), "a\r\nc\r\n");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, root) = setup("#!/bin/sh\n");
        std::fs::set_permissions(root.join("a.ts"), std::fs::Permissions::from_mode(0o755)).unwrap();
        write_file(&root, "a.ts", "#!/bin/sh\necho\n", "#!/bin/sh\n", false).unwrap();
        let mode = std::fs::metadata(root.join("a.ts")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);
    }

    #[test]
    fn refuses_outside_root_and_missing_files() {
        let (d, root) = setup("x");
        std::fs::write(d.path().join("secret"), "s").unwrap();
        assert!(matches!(write_file(&root, "../secret", "y", "s", true), Err(WriteError::Fs(FsError::Outside))));
        assert!(matches!(write_file(&root, "nope.ts", "y", "", true), Err(WriteError::Fs(FsError::NotFound))));
        assert_eq!(std::fs::read_to_string(d.path().join("secret")).unwrap(), "s");
    }
}
