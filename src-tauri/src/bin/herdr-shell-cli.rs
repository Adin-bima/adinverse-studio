// Console-subsystem entry for the CLI (no GUI); on Windows the main exe has no console.
fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let cmd = herdr_shell_lib::cli::parse_cli_or_exit(&argv);
    std::process::exit(herdr_shell_lib::cli::run(cmd));
}
