// Old name of the CLI, kept for one release so existing MCP registrations keep working.
fn main() {
    eprintln!("herdr-shell-cli sudah diganti adinverse-studio-cli; nama lama dihapus di rilis berikutnya.");
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let cmd = adinverse_studio_lib::cli::parse_cli_or_exit(&argv);
    std::process::exit(adinverse_studio_lib::cli::run(cmd));
}
