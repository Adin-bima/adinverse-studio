// Console-subsystem entry for the CLI (no GUI); on Windows the main exe has no console.
fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let cmd = herdr_shell_lib::cli::parse_cli_or_exit(&argv);
    std::process::exit(herdr_shell_lib::cli::run(cmd));
}
