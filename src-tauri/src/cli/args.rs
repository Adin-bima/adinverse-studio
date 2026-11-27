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
    /// Server MCP lewat stdio
    Mcp,
    /// Internal: parse a spreadsheet into CSV inside the sandbox (started by the app)
    #[command(hide = true)]
    TableConvert(TableConvertArgs),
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
    #[arg(last = true, required = true)]
    pub cmd: Vec<String>,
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
    },
    List,
    Cancel {
        id: String,
    },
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

/// `None` bila argv[1] bukan subperintah atau help/version (GUI). Help dan version dicetak
/// clap lalu proses keluar dengan 0; salah parse keluar dengan 2.
pub fn parse_cli(argv: &[OsString]) -> Option<Cmd> {
    if !is_cli_word(argv.get(1)?.to_str()?) {
        return None;
    }
    Some(Cli::parse_from(argv).cmd)
}

/// Untuk binary konsol: selalu CLI, tanpa argumen clap menampilkan error/usage dan keluar.
pub fn parse_cli_or_exit(argv: &[OsString]) -> Cmd {
    Cli::parse_from(argv).cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    #[test]
    fn gui_when_no_subcommand() {
        assert!(parse_cli(&argv(&["adinverse-studio"])).is_none());
        assert!(parse_cli(&argv(&["adinverse-studio", "--minimized"])).is_none());
    }

    #[test]
    fn subcommand_names_come_from_clap() {
        for w in ["remind", "reminders", "heavy", "queue", "mcp", "--help", "help", "--version", "-V"] {
            assert!(is_cli_word(w), "{w}");
        }
        assert!(!is_cli_word("--minimized"));
    }

    #[test]
    fn help_and_version_are_cli() {
        // parse_cli_or_exit/parse_cli would exit the process for these; only check routing.
        assert!(is_cli_word("--help") && is_cli_word("--version"));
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
                assert_eq!(h.cmd, ["pnpm", "test", "--run"]);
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
}
