// Build the console binary herdr-shell-cli and copy it to src-tauri/binaries/
// herdr-shell-cli-<target-triple>[.exe], the name Tauri's bundle.externalBin expects.
// Runs from beforeBuildCommand; Tauri sets TAURI_ENV_DEBUG and TAURI_ENV_TARGET_TRIPLE.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = join(root, "src-tauri");
const debug = process.env.TAURI_ENV_DEBUG === "true";

const host = execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.+)$/m)[1];
const triple = process.env.TAURI_ENV_TARGET_TRIPLE || host;
const exe = triple.includes("windows") ? ".exe" : "";

const outDir = join(tauriDir, "binaries");
const dest = join(outDir, `herdr-shell-cli-${triple}${exe}`);
// The crate's build script needs the externalBin path to exist; release builds get no
// placeholder from build.rs, so make an empty one here. It is replaced below.
mkdirSync(outDir, { recursive: true });
if (!existsSync(dest)) writeFileSync(dest, "");

// Cross-building the MSVC target from Linux/macOS needs cargo-xwin (same runner as
// `tauri build --runner cargo-xwin`); a native Windows host uses plain cargo.
const crossMsvc = triple !== host && triple.endsWith("windows-msvc") && !host.includes("windows");
const args = [crossMsvc ? "xwin" : null, "build", "--manifest-path", join(tauriDir, "Cargo.toml"), "--bin", "herdr-shell-cli"].filter(Boolean);
if (!debug) args.push("--release");
if (triple !== host) args.push("--target", triple);
execFileSync("cargo", args, { stdio: "inherit" });

const profile = debug ? "debug" : "release";
const built = join(tauriDir, "target", ...(triple !== host ? [triple] : []), profile, `herdr-shell-cli${exe}`);
copyFileSync(built, dest);
if (statSync(dest).size === 0) {
  throw new Error(`${dest} is empty: the bundle would ship a broken herdr-shell-cli`);
}
console.log(`herdr-shell-cli-${triple}${exe} ready in src-tauri/binaries`);
