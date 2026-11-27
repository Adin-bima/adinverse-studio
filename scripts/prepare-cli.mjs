// Build the console binaries adinverse-studio-cli and herdr-shell-cli (old-name shim) and copy
// them to src-tauri/binaries/<name>-<target-triple>[.exe], the names Tauri's bundle.externalBin expects.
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
const names = ["adinverse-studio-cli", "herdr-shell-cli"];
// The crate's build script needs the externalBin paths to exist; release builds get no
// placeholder from build.rs, so make empty ones here. They are replaced below.
mkdirSync(outDir, { recursive: true });
for (const name of names) {
  const dest = join(outDir, `${name}-${triple}${exe}`);
  if (!existsSync(dest)) writeFileSync(dest, "");
}

// Cross-building the MSVC target from Linux/macOS needs cargo-xwin (same runner as
// `tauri build --runner cargo-xwin`); a native Windows host uses plain cargo.
const crossMsvc = triple !== host && triple.endsWith("windows-msvc") && !host.includes("windows");
const args = [crossMsvc ? "xwin" : null, "build", "--manifest-path", join(tauriDir, "Cargo.toml"), ...names.flatMap((n) => ["--bin", n])].filter(Boolean);
if (!debug) args.push("--release");
if (triple !== host) args.push("--target", triple);
execFileSync("cargo", args, { stdio: "inherit" });

const profile = debug ? "debug" : "release";
for (const name of names) {
  const dest = join(outDir, `${name}-${triple}${exe}`);
  const built = join(tauriDir, "target", ...(triple !== host ? [triple] : []), profile, `${name}${exe}`);
  copyFileSync(built, dest);
  if (statSync(dest).size === 0) {
    throw new Error(`${dest} is empty: the bundle would ship a broken ${name}`);
  }
  console.log(`${name}-${triple}${exe} ready in src-tauri/binaries`);
}
