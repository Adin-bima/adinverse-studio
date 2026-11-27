//! Parent side of spreadsheet parsing: runs `table-convert` in a child process with hard
//! memory/CPU/wall-clock limits and keeps its CSV output in a per-file cache directory.
//! A hostile workbook can at worst kill the child; the GUI only reads the bounded CSV.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::convert::{self, SheetSel, SourceStamp, NAMES_FILE, SOURCE_FILE};
use super::sheet_src::SheetSource;
use super::SHEET_FAILED;

/// Exit code of `table-convert` for a handled error; the message is on stderr.
pub const EXIT_HANDLED: i32 = 3;
/// Bump when the cache layout or CSV rules change: old entries are then never hit.
const CACHE_VERSION: u32 = 1;
const USED_FILE: &str = ".used";
const MAX_ERR_BYTES: u64 = 2048;
const MAX_NAMES_JSON: u64 = 4 * 1024 * 1024;
/// Longest sheet name shown, in chars (Excel itself allows 31).
pub const MAX_SHEET_NAME_CHARS: usize = 256;

/// Limits of the converter child.
///
/// Per OS: Linux and other Unix set `RLIMIT_AS` and `RLIMIT_CPU`; macOS does not enforce
/// `RLIMIT_AS`, so there only the CPU limit and the wall-clock timeout apply (a hostile
/// sheet can use a lot of memory for up to 30 s before it is killed). Windows puts the
/// child in a job object with a per-process memory limit and a CPU time limit.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Address space (Unix except macOS) / committed memory (Windows) of the child.
    pub mem_bytes: u64,
    pub cpu_secs: u64,
    pub wall: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { mem_bytes: 1536 * 1024 * 1024, cpu_secs: 30, wall: Duration::from_secs(30) }
    }
}

pub struct Converter {
    /// Binary that understands `table-convert` (the app itself or `adinverse-studio-cli`).
    pub exe: PathBuf,
    /// `<cache>/tables`; one sub-directory per file version.
    pub cache_root: PathBuf,
    pub limits: Limits,
    /// LRU cap for everything under `cache_root`.
    pub cache_cap: u64,
}

pub const CACHE_CAP: u64 = 500 * 1024 * 1024;

impl Converter {
    pub fn for_app() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cache_root = dirs::cache_dir()
            .ok_or("folder cache tidak ditemukan")?
            .join(crate::control::APP_IDENTIFIER)
            .join("tables");
        Ok(Converter { exe, cache_root, limits: Limits::default(), cache_cap: CACHE_CAP })
    }

    /// Sheet names, cleaned for display (see [`clean_sheet_name`]).
    pub fn sheet_names(&self, path: &Path) -> Result<Vec<String>, String> {
        let (canon, stamp, dir) = self.entry(path)?;
        let names = dir.join(NAMES_FILE);
        if !names.is_file() {
            self.convert(&canon, stamp, SheetSel::Names, &dir, &names)?;
        }
        let v: Vec<String> = read_json(&names, MAX_NAMES_JSON)?;
        self.done(&dir);
        Ok(v.iter().map(|n| clean_sheet_name(n)).collect())
    }

    /// A cache hit needs both the sheet's meta and its CSV, and they must open; anything
    /// less is a miss: that sheet's files are removed and the child runs once more.
    pub fn load_sheet(&self, path: &Path, index: usize) -> Result<SheetSource, String> {
        let (canon, stamp, dir) = self.entry(path)?;
        let meta = dir.join(convert::meta_file(index));
        if meta.is_file() && dir.join(convert::csv_file(index)).is_file() {
            if let Ok(s) = SheetSource::open_dir(&dir, index) {
                self.done(&dir);
                return Ok(s);
            }
        }
        remove_sheet_files(&dir, index);
        self.convert(&canon, stamp, SheetSel::Index(index), &dir, &meta)?;
        let s = SheetSource::open_dir(&dir, index)?;
        self.done(&dir);
        Ok(s)
    }

    /// Canonical path, its stamp and its cache directory (created), keyed by path + stamp.
    fn entry(&self, path: &Path) -> Result<(PathBuf, SourceStamp, PathBuf), String> {
        let canon = dunce::canonicalize(path).map_err(|e| format!("File tidak bisa dibuka: {e}"))?;
        let md = std::fs::metadata(&canon).map_err(|e| e.to_string())?;
        let stamp = SourceStamp::of(&md);
        let dir = self.cache_root.join(cache_key(&canon, stamp));
        crate::control::ensure_private_dir(&dir).map_err(|e| format!("folder cache: {e}"))?;
        Ok((canon, stamp, dir))
    }

    /// Runs the child; succeeds when `want` exists afterwards (values can be complete even
    /// when the child died later, while reading formulas).
    fn convert(
        &self,
        input: &Path,
        expected: SourceStamp,
        sel: SheetSel,
        dir: &Path,
        want: &Path,
    ) -> Result<(), String> {
        let r = run_child(&self.exe, input, sel, dir, self.limits);
        let got: Option<SourceStamp> = read_json(&dir.join(SOURCE_FILE), 1024).ok();
        if got.is_some_and(|g| g != expected) {
            // the file changed between the key and the read: this run's output holds other
            // content. Other sheets' files may belong to a live SheetSource, so keep them.
            discard_run(dir, sel);
            return Err(convert::CHANGED.to_string());
        }
        if want.is_file() {
            return Ok(());
        }
        Err(r.err().unwrap_or_else(|| SHEET_FAILED.to_string()))
    }

    fn done(&self, dir: &Path) {
        let _ = File::create(dir.join(USED_FILE));
        prune(&self.cache_root, self.cache_cap, dir);
    }
}

/// Removes what one child run wrote (its sheet or the names list, plus `source.json`).
fn discard_run(dir: &Path, sel: SheetSel) {
    match sel {
        SheetSel::Index(i) => remove_sheet_files(dir, i),
        SheetSel::Names => {
            let _ = std::fs::remove_file(dir.join(NAMES_FILE));
        }
    }
    let _ = std::fs::remove_file(dir.join(SOURCE_FILE));
}

fn remove_sheet_files(dir: &Path, index: usize) {
    for name in [convert::meta_file(index), convert::csv_file(index), convert::formulas_file(index)] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// Sheet name for display: at most [`MAX_SHEET_NAME_CHARS`] chars, without C0 controls,
/// DEL, bidi overrides/isolates (U+202A–202E, U+2066–2069), zero-width and direction marks
/// (U+200B–200F) or U+FEFF, so a name cannot hide or reorder the text around it.
pub fn clean_sheet_name(name: &str) -> String {
    name.chars()
        .filter(|&c| {
            !matches!(c,
                '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
        .take(MAX_SHEET_NAME_CHARS)
        .collect()
}

/// Cache directories with a live `SheetSource` (a multiset: one entry per source).
static LIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Marks a cache directory as in use while it lives; `prune` skips such directories.
#[derive(Debug)]
pub struct LiveDir(PathBuf);

impl LiveDir {
    pub fn new(dir: &Path) -> Self {
        LIVE.lock().unwrap_or_else(|e| e.into_inner()).push(dir.to_path_buf());
        LiveDir(dir.to_path_buf())
    }
}

impl Drop for LiveDir {
    fn drop(&mut self) {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = live.iter().position(|p| *p == self.0) {
            live.swap_remove(i);
        }
    }
}

fn is_live(dir: &Path) -> bool {
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == dir)
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path, max: u64) -> Result<T, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.take(max + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > max {
        return Err(SHEET_FAILED.to_string());
    }
    serde_json::from_slice(&buf).map_err(|_| SHEET_FAILED.to_string())
}

/// FNV-1a 64 over version, canonical path, size and mtime.
fn cache_key(canon: &Path, s: SourceStamp) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    eat(&CACHE_VERSION.to_le_bytes());
    eat(canon.as_os_str().as_encoded_bytes());
    eat(&[0]);
    eat(&s.len.to_le_bytes());
    eat(&s.mtime_ns.to_le_bytes());
    format!("{h:016x}")
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

fn last_used(dir: &Path) -> std::time::SystemTime {
    std::fs::metadata(dir.join(USED_FILE))
        .or_else(|_| std::fs::metadata(dir))
        .and_then(|m| m.modified())
        .unwrap_or(std::time::UNIX_EPOCH)
}

/// Removes least recently used entries until the total is at most `cap`; `keep` and
/// directories with a live source stay.
pub fn prune(root: &Path, cap: u64, keep: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    let mut entries: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .map(|p| (last_used(&p), dir_size(&p), p))
        .collect();
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.0);
    for (_, size, p) in entries {
        if total <= cap {
            break;
        }
        if p == keep || is_live(&p) {
            continue;
        }
        if std::fs::remove_dir_all(&p).is_ok() {
            total -= size;
        }
    }
}

static NONCE: AtomicU64 = AtomicU64::new(0);

/// Spawns `exe table-convert` with the limits and waits at most `limits.wall`.
pub fn run_child(exe: &Path, input: &Path, sel: SheetSel, out: &Path, limits: Limits) -> Result<(), String> {
    let err_path = out.join(format!(
        "err-{}-{}.txt",
        std::process::id(),
        NONCE.fetch_add(1, Ordering::Relaxed)
    ));
    let err_file = File::create(&err_path).map_err(|e| format!("folder cache: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.arg("table-convert")
        .arg("--in")
        .arg(input)
        .arg("--sheet")
        .arg(sel.to_string())
        .arg("--out")
        .arg(out)
        .arg("--max-mem")
        .arg(limits.mem_bytes.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err_file);
    limit_command(&mut cmd, limits);
    let result = spawn_and_wait(&mut cmd, limits);
    let detail = read_err_file(&err_path);
    let _ = std::fs::remove_file(&err_path);
    match result? {
        Some(0) => Ok(()),
        Some(EXIT_HANDLED) if !detail.is_empty() => Err(detail),
        _ => Err(format!("{SHEET_FAILED}: pembaca berhenti (memori atau format tidak didukung)")),
    }
}

fn read_err_file(p: &Path) -> String {
    let mut s = String::new();
    if let Ok(f) = File::open(p) {
        let mut buf = Vec::new();
        let _ = f.take(MAX_ERR_BYTES).read_to_end(&mut buf);
        s = String::from_utf8_lossy(&buf).trim().to_string();
    }
    s
}

/// `Ok(Some(code))` on exit, `Ok(None)` when ended by a signal, `Err` on spawn failure or
/// timeout (the child is killed).
fn spawn_and_wait(cmd: &mut Command, limits: Limits) -> Result<Option<i32>, String> {
    let mut child = cmd.spawn().map_err(|e| format!("Pembaca spreadsheet tidak bisa dijalankan: {e}"))?;
    #[cfg(windows)]
    let _job = match win::MemJob::new(limits.mem_bytes, limits.cpu_secs).and_then(|j| j.assign(&child).map(|()| j)) {
        Ok(j) => j,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Pembaca spreadsheet tidak bisa dibatasi: {e}"));
        }
    };
    let deadline = Instant::now() + limits.wall;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Ok(st.code()),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{SHEET_FAILED}: waktu baca habis ({} detik)",
                    limits.wall.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    }
}

#[cfg(unix)]
fn limit_command(cmd: &mut Command, limits: Limits) {
    use std::os::unix::process::CommandExt;
    #[cfg(not(target_os = "macos"))]
    let mem = limits.mem_bytes as libc::rlim_t;
    let cpu = limits.cpu_secs as libc::rlim_t;
    #[cfg(target_os = "linux")]
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: setrlimit, prctl, getppid and _exit are async-signal-safe and touch no
    // parent memory.
    unsafe {
        cmd.pre_exec(move || {
            // macOS does not enforce RLIMIT_AS and may reject it, which would break every open
            #[cfg(not(target_os = "macos"))]
            {
                let as_lim = libc::rlimit { rlim_cur: mem, rlim_max: mem };
                if libc::setrlimit(libc::RLIMIT_AS, &as_lim) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            // SIGXCPU at the soft limit, SIGKILL one second later
            let cpu_lim = libc::rlimit { rlim_cur: cpu, rlim_max: cpu + 1 };
            if libc::setrlimit(libc::RLIMIT_CPU, &cpu_lim) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            #[cfg(target_os = "linux")]
            {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
            }
            Ok(())
        });
    }
}

#[cfg(windows)]
fn limit_command(cmd: &mut Command, _limits: Limits) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

/// Child side: applies the memory limit to the current process as well (covers the short
/// moment on Windows before the parent assigns the job, and manual runs). On Windows the
/// job also gets the CPU time limit of [`Limits::default`].
pub fn limit_self(mem_bytes: u64) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = mem_bytes; // RLIMIT_AS is not enforced there; only CPU and wall limits apply
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mem = mem_bytes as libc::rlim_t;
        // SAFETY: plain syscall with a valid struct.
        unsafe {
            let mut cur = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            if libc::getrlimit(libc::RLIMIT_AS, &mut cur) == 0 && cur.rlim_cur <= mem {
                return Ok(()); // already at or below (set by the parent)
            }
            let lim = libc::rlimit { rlim_cur: mem, rlim_max: mem };
            if libc::setrlimit(libc::RLIMIT_AS, &lim) != 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let job = win::MemJob::new(mem_bytes, Limits::default().cpu_secs).map_err(|e| e.to_string())?;
        job.assign_self().map_err(|e| e.to_string())?;
        // the handle closes at exit; the limit stays for the process lifetime
        std::mem::forget(job);
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use std::io;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOB_OBJECT_LIMIT_PROCESS_TIME,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// Job object with a per-process committed memory limit and user-mode CPU time limit;
    /// closing the last handle kills every process still in it.
    pub struct MemJob(HANDLE);

    impl MemJob {
        pub fn new(mem_bytes: u64, cpu_secs: u64) -> io::Result<Self> {
            // SAFETY: plain Win32 calls; `info` outlives the call and its size is passed.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = MemJob(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                    | JOB_OBJECT_LIMIT_PROCESS_TIME;
                // 100 ns units
                info.BasicLimitInformation.PerProcessUserTimeLimit =
                    i64::try_from(cpu_secs.saturating_mul(10_000_000)).unwrap_or(i64::MAX);
                info.ProcessMemoryLimit = usize::try_from(mem_bytes).unwrap_or(usize::MAX);
                let ok = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(job)
            }
        }

        pub fn assign(&self, child: &std::process::Child) -> io::Result<()> {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: both handles are open; the child has not been reaped.
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle().cast()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn assign_self(&self) -> io::Result<()> {
            // SAFETY: the job handle is open; GetCurrentProcess is a pseudo handle.
            if unsafe { AssignProcessToJobObject(self.0, GetCurrentProcess()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for MemJob {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateJobObjectW and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_changes_with_stamp_and_path() {
        let s = SourceStamp { len: 10, mtime_ns: 5 };
        let a = cache_key(Path::new("/a/b.xlsx"), s);
        assert_eq!(a.len(), 16);
        assert_eq!(a, cache_key(Path::new("/a/b.xlsx"), s));
        assert_ne!(a, cache_key(Path::new("/a/c.xlsx"), s));
        assert_ne!(a, cache_key(Path::new("/a/b.xlsx"), SourceStamp { len: 11, mtime_ns: 5 }));
        assert_ne!(a, cache_key(Path::new("/a/b.xlsx"), SourceStamp { len: 10, mtime_ns: 6 }));
    }

    #[test]
    fn sheet_names_are_cleaned() {
        assert_eq!(clean_sheet_name("Data\u{202e}gpj.exe\u{0}\t2026\u{feff}\u{200b}\u{2066}"), "Datagpj.exe2026");
        assert_eq!(clean_sheet_name("Penjualan Q1"), "Penjualan Q1");
        let long = "é".repeat(300);
        assert_eq!(clean_sheet_name(&long).chars().count(), MAX_SHEET_NAME_CHARS);
    }

    #[test]
    fn changed_run_keeps_other_sheets_files() {
        let d = tempfile::tempdir().unwrap();
        for n in [
            convert::csv_file(0),
            convert::formulas_file(0),
            convert::meta_file(1),
            convert::csv_file(1),
            SOURCE_FILE.to_string(),
            NAMES_FILE.to_string(),
        ] {
            std::fs::write(d.path().join(n), "x").unwrap();
        }
        discard_run(d.path(), SheetSel::Index(1));
        let has = |n: String| d.path().join(n).exists();
        assert!(has(convert::csv_file(0)) && has(convert::formulas_file(0)) && has(NAMES_FILE.to_string()));
        assert!(!has(convert::csv_file(1)) && !has(convert::meta_file(1)) && !has(SOURCE_FILE.to_string()));
    }

    #[test]
    fn prune_skips_live_dirs() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path().join("live");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("0.csv"), vec![b'x'; 100]).unwrap();
        let guard = LiveDir::new(&d);
        let other = root.path().join("other");
        prune(root.path(), 0, &other);
        assert!(d.exists());
        drop(guard);
        prune(root.path(), 0, &other);
        assert!(!d.exists());
    }

    #[test]
    fn prune_drops_least_recently_used_first() {
        let root = tempfile::tempdir().unwrap();
        let mk = |name: &str, bytes: usize, age_s: u64| {
            let d = root.path().join(name);
            std::fs::create_dir(&d).unwrap();
            std::fs::write(d.join("0.csv"), vec![b'x'; bytes]).unwrap();
            let f = File::create(d.join(USED_FILE)).unwrap();
            f.set_modified(std::time::SystemTime::now() - Duration::from_secs(age_s)).unwrap();
            d
        };
        let old = mk("old", 400, 300);
        let mid = mk("mid", 400, 200);
        let new = mk("new", 400, 100);
        // the kept entry survives even when it is the oldest
        prune(root.path(), 900, &old);
        assert!(old.exists() && !mid.exists() && new.exists());
        prune(root.path(), 10_000, &new);
        assert!(old.exists());
        prune(root.path(), 500, &new);
        assert!(!old.exists() && new.exists());
    }
}
