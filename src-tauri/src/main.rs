// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    match adinverse_studio_lib::cli::parse_cli(&argv) {
        Some(cmd) => std::process::exit(adinverse_studio_lib::cli::run(cmd)),
        None => {
            adinverse_studio_lib::app::render::apply_early();
            adinverse_studio_lib::run()
        }
    }
}
