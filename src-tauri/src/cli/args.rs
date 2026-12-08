use std::ffi::OsString;

use clap::{Args, CommandFactory, Parser, Subcommand};

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Jadwalkan atau batalkan pengingat
    Remind(RemindArgs),
    /// Daftar pengingat
    Reminders,
    /// Jalankan perintah berat lewat antrean memori
    Heavy(HeavyArgs),
    /// Antrean tugas agent
    #[command(subcommand)]
    Queue(QueueCmd),
    /// Pinjam slot gate atau akun; lepas dengan `lease release`
    #[command(subcommand)]
    Lease(LeaseCmd),
    /// Status kunci favorit (untuk hook)
    #[command(subcommand)]
    Favorite(FavoriteCmd),
    /// Server MCP lewat stdio
    Mcp,
    /// Internal: hook agent (dipanggil Claude Code)
    #[command(subcommand, hide = true)]
    Hook(HookCmd),
    /// Internal: parse a spreadsheet into CSV inside the sandbox (started by the app)
    #[command(hide = true)]
    TableConvert(TableConvertArgs),
}

#[derive(Debug, Subcommand)]
pub enum HookCmd {
    #[command(name = "pre-tool-use")]
    PreToolUse,
}

#[derive(Debug, Args)]
pub struct TableConvertArgs {
    #[arg(long = "in")]
    pub input: std::path::PathBuf,
    /// Sheet index or `names`
    #[arg(long)]
    pub sheet: crate::fs::table::convert::SheetSel,
    #[arg(long)]
    pub out: std::path::PathBuf,
    /// Memory limit in bytes applied by the child to itself as well
    #[arg(long)]
    pub max_mem: Option<u64>,
}

#[derive(Debug, Args)]
pub struct RemindArgs {
    #[arg(long)]
    pub at: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub cancel: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Args)]
pub struct HeavyArgs {
    /// Perkiraan memori (MB)
    #[arg(long)]
    pub expect: Option<u64>,
    /// Gate: heavy, browser, atau gate project
    #[arg(long, default_value = "heavy")]
    pub gate: String,
    #[arg(last = true, required = true)]
    pub cmd: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum FavoriteCmd {
    /// Boleh dibersihkan? Exit 0 = boleh, 3 = terkunci (favorit belum selesai), 1 = error
    Status {
        /// Folder yang mau ditutup atau dihapus
        path: std::path::PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum QueueCmd {
    Add {
        #[arg(long)]
        title: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        session: String,
        #[arg(long)]
        cwd: String,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, default_value = "claude")]
        agent: String,
        /// Persona asisten Studio (mis. fe-assistant); menghitung ke batas asistennya
        #[arg(long)]
        persona: Option<String>,
    },
    List,
    Cancel {
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum LeaseCmd {
    /// Pinjam satu slot gate; mencetak id lease
    Acquire {
        /// Gate: heavy, browser, atau gate project
        #[arg(long)]
        gate: String,
        /// Perkiraan memori (MB)
        #[arg(long)]
        expect: Option<u64>,
        /// Batas tunggu (detik)
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
    /// Pinjam satu akun dari tiap pool (semua atau tidak sama sekali)
    Account {
        #[arg(long = "pool", required = true)]
        pools: Vec<String>,
        /// Batas tunggu (detik)
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
    /// Lepas lease (id berawalan s atau a)
    Release { id: String },
    /// Perpanjang umur lease
    Renew { id: String },
    /// Daftar lease aktif
    List,
}

#[derive(Debug, Parser)]
#[command(name = "adinverse-studio", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

const META: [&str; 5] = ["--help", "-h", "help", "--version", "-V"];

fn is_cli_word(word: &str) -> bool {
    META.contains(&word) || Cli::command().get_subcommands().any(|c| c.get_name() == word)
}

const DEFAULT_BIN: &str = "adinverse-studio-cli";

fn is_version_flag(word: &str) -> bool {
    word == "--version" || word == "-V"
}

/// `{bin} {app}` lalu baris engine; `herdr` None bila binary tidak ditemukan.
pub fn version_text(bin: &str, app: &str, herdr: Option<&str>) -> String {
    match herdr {
        Some(v) => format!("{bin} {app}\nengine: herdr {v}"),
        None => format!("{bin} {app}\nengine: herdr tidak ditemukan"),
    }
}

fn bin_name(argv: &[OsString]) -> String {
    argv.first()
        .map(std::path::Path::new)
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_BIN)
        .to_string()
}

fn print_version(argv: &[OsString]) -> ! {
    let herdr = crate::herdr::herdr_version();
    println!("{}", version_text(&bin_name(argv), env!("CARGO_PKG_VERSION"), herdr.as_deref()));
    std::process::exit(0)
}

/// `None` bila argv[1] bukan subperintah atau help/version (GUI). Help dan version dicetak
/// clap lalu proses keluar dengan 0; salah parse keluar dengan 2.
pub fn parse_cli(argv: &[OsString]) -> Option<Cmd> {
    let first = argv.get(1)?.to_str()?;
    if !is_cli_word(first) {
        return None;
    }
    if is_version_flag(first) {
        print_version(argv);
    }
    Some(parse_or_hook_fallback(argv))
}

/// Claude Code reads exit 2 as "block", and clap exits 2 on a parse error. For `hook ...`
/// a bad argument therefore still allows (exit 0 via the stub) instead of blocking.
fn parse_or_hook_fallback(argv: &[OsString]) -> Cmd {
    let is_hook = argv.get(1).and_then(|a| a.to_str()) == Some("hook");
    match Cli::try_parse_from(argv) {
        Ok(cli) => cli.cmd,
        Err(_) if is_hook => Cmd::Hook(HookCmd::PreToolUse),
        Err(e) => e.exit(),
    }
}

/// Untuk binary konsol: selalu CLI, tanpa argumen clap menampilkan error/usage dan keluar.
pub fn parse_cli_or_exit(argv: &[OsString]) -> Cmd {
    if argv.get(1).and_then(|a| a.to_str()).is_some_and(is_version_flag) {
        print_version(argv);
    }
    parse_or_hook_fallback(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    #[test]
    fn version_text_with_herdr() {
        assert_eq!(
            version_text("adinverse-studio-cli", "0.4.0-alpha.1", Some("0.8.0")),
            "adinverse-studio-cli 0.4.0-alpha.1\nengine: herdr 0.8.0"
        );
    }

    #[test]
    fn version_text_without_herdr() {
        let t = version_text("adinverse-studio-cli", "0.4.0-alpha.1", None);
        assert_eq!(t.lines().nth(1), Some("engine: herdr tidak ditemukan"));
    }

    #[test]
    fn bin_name_uses_file_stem_with_fallback() {
        assert_eq!(bin_name(&argv(&["/usr/bin/adinverse-studio-cli"])), "adinverse-studio-cli");
        assert_eq!(bin_name(&argv(&["C:/x/adinverse-studio.exe"])), "adinverse-studio");
        assert_eq!(bin_name(&[]), "adinverse-studio-cli");
    }

    #[test]
    fn gui_when_no_subcommand() {
        assert!(parse_cli(&argv(&["adinverse-studio"])).is_none());
        assert!(parse_cli(&argv(&["adinverse-studio", "--minimized"])).is_none());
    }

    #[test]
    fn subcommand_names_come_from_clap() {
        for w in ["remind", "reminders", "heavy", "queue", "lease", "mcp", "--help", "help", "--version", "-V"] {
            assert!(is_cli_word(w), "{w}");
        }
        assert!(!is_cli_word("--minimized"));
    }

    #[test]
    fn help_and_version_are_cli() {
        // parse_cli_or_exit/parse_cli would exit the process for these; only check routing.
        assert!(is_cli_word("--help") && is_cli_word("--version"));
    }

    #[test]
    fn hook_pre_tool_use_parses() {
        assert!(matches!(
            parse_cli(&argv(&["adinverse-studio-cli", "hook", "pre-tool-use"])),
            Some(Cmd::Hook(HookCmd::PreToolUse))
        ));
        assert!(is_cli_word("hook"));
        assert!(matches!(
            parse_cli(&argv(&["adinverse-studio-cli", "hook", "bogus"])),
            Some(Cmd::Hook(HookCmd::PreToolUse))
        ));
    }

    #[test]
    fn lease_subcommands_parse() {
        match parse_cli(&argv(&["adinverse-studio", "lease", "acquire", "--gate", "browser"])) {
            Some(Cmd::Lease(LeaseCmd::Acquire { gate, timeout, expect })) => {
                assert_eq!(gate, "browser");
                assert_eq!(timeout, 120);
                assert_eq!(expect, None);
            }
            _ => panic!(),
        }
        match parse_cli(&argv(&["adinverse-studio", "lease", "account", "--pool", "admin", "--pool", "bo"])) {
            Some(Cmd::Lease(LeaseCmd::Account { pools, timeout })) => {
                assert_eq!(pools, ["admin", "bo"]);
                assert_eq!(timeout, 120);
            }
            _ => panic!(),
        }
        assert!(is_cli_word("lease"));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_survive_parsing() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(b"/tmp/\xff\xfe.xlsx".to_vec());
        let mut a = argv(&["adinverse-studio", "table-convert", "--in"]);
        a.push(bad.clone());
        a.extend(argv(&["--sheet", "names", "--out", "/tmp/o"]));
        match parse_cli(&a) {
            Some(Cmd::TableConvert(t)) => assert_eq!(t.input.as_os_str(), bad.as_os_str()),
            _ => panic!(),
        }
        // a non-UTF-8 first argument is not a subcommand: the GUI starts instead of a panic
        assert!(parse_cli(&[OsString::from("adinverse-studio"), bad]).is_none());
    }

    #[test]
    fn remind_and_heavy_parse() {
        match parse_cli(&argv(&["adinverse-studio", "remind", "--at", "+30m", "cek build"])) {
            Some(Cmd::Remind(a)) => {
                assert_eq!(a.at.as_deref(), Some("+30m"));
                assert_eq!(a.message.as_deref(), Some("cek build"));
            }
            _ => panic!(),
        }
        match parse_cli(&argv(&["adinverse-studio", "heavy", "--expect", "3000", "--", "pnpm", "test", "--run"])) {
            Some(Cmd::Heavy(h)) => {
                assert_eq!(h.expect, Some(3000));
                assert_eq!(h.gate, "heavy");
                assert_eq!(h.cmd, ["pnpm", "test", "--run"]);
            }
            _ => panic!(),
        }
        match parse_cli(&argv(&["adinverse-studio", "heavy", "--gate", "browser", "--", "npx", "playwright", "test"])) {
            Some(Cmd::Heavy(h)) => {
                assert_eq!(h.gate, "browser");
                assert_eq!(h.cmd, ["npx", "playwright", "test"]);
            }
            _ => panic!(),
        }
        assert!(matches!(
            parse_cli(&argv(&["adinverse-studio", "queue", "cancel", "t1"])),
            Some(Cmd::Queue(QueueCmd::Cancel { .. }))
        ));
        match parse_cli(&argv(&["adinverse-studio", "table-convert", "--in", "a.xlsx", "--sheet", "2", "--out", "/tmp/o"])) {
            Some(Cmd::TableConvert(t)) => {
                assert_eq!(t.sheet, crate::fs::table::convert::SheetSel::Index(2));
                assert_eq!(t.max_mem, None);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn queue_add_persona() {
        let cmd = parse_cli(&argv(&[
            "adinverse-studio", "queue", "add", "--title", "a", "--prompt", "b", "--session", "s", "--cwd", "/x", "--persona", "fe-assistant",
        ]));
        match cmd {
            Some(Cmd::Queue(QueueCmd::Add { persona, agent, .. })) => {
                assert_eq!(persona.as_deref(), Some("fe-assistant"));
                assert_eq!(agent, "claude");
            }
            _ => panic!(),
        }
    }
}
