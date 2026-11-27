use std::{env, fs, path::Path};

fn main() {
    // bundle.externalBin needs src-tauri/binaries/<cli>-<triple> to exist at build time for
    // both CLI binaries. `pnpm tauri build` puts the real binaries there
    // (scripts/prepare-cli.mjs, which also checks they are not empty). Debug builds and tests
    // get empty placeholders; release builds never do, so a release bundle cannot ship a
    // 0-byte CLI by accident.
    let target = env::var("TARGET").unwrap_or_default();
    let ext = if target.contains("windows") { ".exe" } else { "" };
    if env::var("PROFILE").as_deref() == Ok("debug") {
        for name in ["adinverse-studio-cli", "herdr-shell-cli"] {
            let placeholder = Path::new("binaries").join(format!("{name}-{target}{ext}"));
            if !placeholder.exists() {
                let _ = fs::create_dir_all("binaries");
                let _ = fs::write(&placeholder, b"");
            }
        }
    }
    tauri_build::build()
}
