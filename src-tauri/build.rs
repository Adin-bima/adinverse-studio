use std::{env, fs, path::Path};

fn main() {
    // bundle.externalBin needs src-tauri/binaries/herdr-shell-cli-<triple> to exist at
    // build time. `pnpm tauri build` puts the real binary there (scripts/prepare-cli.mjs,
    // which also checks it is not empty). Debug builds and tests get an empty placeholder;
    // release builds never do, so a release bundle cannot ship a 0-byte CLI by accident.
    let target = env::var("TARGET").unwrap_or_default();
    let ext = if target.contains("windows") { ".exe" } else { "" };
    let placeholder = Path::new("binaries").join(format!("herdr-shell-cli-{target}{ext}"));
    if env::var("PROFILE").as_deref() == Ok("debug") && !placeholder.exists() {
        let _ = fs::create_dir_all("binaries");
        let _ = fs::write(&placeholder, b"");
    }
    tauri_build::build()
}
