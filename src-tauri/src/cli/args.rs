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
#[command(name = "herdr-shell", version)]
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
pub fn parse_cli(argv: &[String]) -> Option<Cmd> {
    if !is_cli_word(argv.get(1)?) {
        return None;
    }
    Some(Cli::parse_from(argv).cmd)
}

/// Untuk binary konsol: selalu CLI, tanpa argumen clap menampilkan error/usage dan keluar.
pub fn parse_cli_or_exit(argv: &[String]) -> Cmd {
    Cli::parse_from(argv).cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn gui_when_no_subcommand() {
        assert!(parse_cli(&argv(&["herdr-shell"])).is_none());
        assert!(parse_cli(&argv(&["herdr-shell", "--minimized"])).is_none());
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

    #[test]
    fn remind_and_heavy_parse() {
        match parse_cli(&argv(&["herdr-shell", "remind", "--at", "+30m", "cek build"])) {
            Some(Cmd::Remind(a)) => {
                assert_eq!(a.at.as_deref(), Some("+30m"));
                assert_eq!(a.message.as_deref(), Some("cek build"));
            }
            _ => panic!(),
        }
        match parse_cli(&argv(&["herdr-shell", "heavy", "--expect", "3000", "--", "pnpm", "test", "--run"])) {
            Some(Cmd::Heavy(h)) => {
                assert_eq!(h.expect, Some(3000));
                assert_eq!(h.cmd, ["pnpm", "test", "--run"]);
            }
            _ => panic!(),
        }
        assert!(matches!(
            parse_cli(&argv(&["herdr-shell", "queue", "cancel", "t1"])),
            Some(Cmd::Queue(QueueCmd::Cancel { .. }))
        ));
    }
}
