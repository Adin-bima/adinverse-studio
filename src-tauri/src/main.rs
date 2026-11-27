// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    match herdr_shell_lib::cli::parse_cli(&argv) {
        Some(cmd) => std::process::exit(herdr_shell_lib::cli::run(cmd)),
        None => {
            herdr_shell_lib::app::render::apply_early();
            herdr_shell_lib::run()
        }
    }
}
