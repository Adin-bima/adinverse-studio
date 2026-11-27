# Adinverse Studio — Rename, Migrasi, dan Kredit herdr — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Herdr Shell berganti nama jadi Adinverse Studio (identifier, binary, MCP, data), instalasi lama dimigrasi sekali jalan, dan herdr diberi kredit sebagai engine.

**Architecture:** Rename mekanis di Cargo/Tauri/frontend. Satu modul Rust baru `migrate` menyalin folder data lama ke folder baru lewat folder sementara + rename atomik, dipanggil di awal GUI dan CLI. Migrasi entri MCP memakai pemasang agent yang ada, dengan nama server sebagai parameter. Binary `herdr-shell-cli` tetap ada satu rilis sebagai shim.

**Tech Stack:** Rust (Tauri 2, clap, tokio, interprocess), Svelte 5 + TypeScript, Vitest, cargo test.

**Spec:** `docs/superpowers/specs/2026-11-27-adinverse-studio-personas-design.md` — Bagian 1, bagian "Kredit", dan keputusan review no. 6.

## Global Constraints

- Nama baru: app `Adinverse Studio`, identifier `dev.adin.adinverse-studio`, GUI `adinverse-studio`, CLI `adinverse-studio-cli`, server MCP `adinverse-studio`, repo `adinverse-studio`.
- Identifier lama: `dev.adin.herdr-shell`; server MCP lama: `herdr-shell`; CLI lama: `herdr-shell-cli`.
- Folder lama tidak dihapus atau diubah oleh migrasi.
- Kredit README, baris pertama setelah judul: "Adinverse Studio adalah GUI di atas [herdr](https://herdr.dev). Session, pane, dan agent dijalankan oleh herdr."
- Teks UI tetap bahasa Indonesia, nada sama dengan string yang ada.
- Tidak ada data klien (nama project, tiket, akun) di repo ini.
- Build Rust: `CARGO_BUILD_JOBS=2`, perintah berat dibungkus `herdr-shell-cli heavy --` (CLI terpasang di mesin). Verifikasi akhir: `pnpm ci:local`.
- Build dan rilis lokal saja; tidak memakai GitHub Actions.
- `HERDR_*` env var milik engine herdr: jangan di-rename.

## Review Focus

1. **App lama masih berjalan saat Adinverse Studio pertama dibuka** → migrasi menunggu, user diminta menutup app lama, lalu "Coba lagi" berhasil tanpa restart manual. (Task 3)
2. **CLI dan GUI start bersamaan di instalasi baru** → hanya satu migrasi menang, yang lain melihat hasil lengkap; tidak ada folder setengah jadi. (Task 1)
3. **Migrasi terputus di tengah (crash, disk penuh)** → folder baru tidak terbentuk setengah; start berikutnya mengulang dan membersihkan sisa folder sementara. (Task 1)
4. **Agent yang CLI-nya hilang atau config-nya tidak bisa dibaca** → agent itu dilaporkan gagal, agent lain tetap dimigrasi, entri lama dibiarkan bila entri baru gagal dipasang. (Task 4)
5. **Instalasi baru tanpa folder lama** → tidak error, penanda tetap ditulis, tidak ada notifikasi migrasi. (Task 1)

---

### Task 1: Modul migrasi folder data

**Files:**
- Create: `src-tauri/src/migrate.rs`
- Modify: `src-tauri/src/lib.rs` (tambah `pub mod migrate;`)

**Interfaces:**
- Produces:
  - `pub const MARKER: &str = "migrated-from-herdr-shell.json";` — isi JSON `{"data": true, "mcp": bool, "at": "<RFC 3339>"}`.
  - `pub enum Outcome { AlreadyDone, Fresh, Copied { files: usize } }`
  - `pub fn migrate_dir(old: &Path, new: &Path) -> io::Result<Outcome>`
  - `pub fn mcp_done(new: &Path) -> bool` dan `pub fn mark_mcp_done(new: &Path) -> io::Result<()>`
  - `pub fn legacy_data_dir() -> Option<PathBuf>` = `dirs::data_dir()/dev.adin.herdr-shell`

Aturan `migrate_dir`:
- Penanda ada di `new` → `AlreadyDone`.
- `old` tidak ada → buat `new` (via `control::ensure_private_dir`), tulis penanda `mcp: true` (tidak ada yang perlu dimigrasi) → `Fresh`.
- Selain itu: hapus sisa `new` + `.migrating-*` lama; salin rekursif `old` ke `<new>.migrating-<pid>`, **lewati** `*.lock`, `control.sock`, dan symlink; tulis penanda `mcp: false` di folder sementara; `rename` ke `new`. Kalau `new` sudah ada (pemenang lain, atau webview sempat membuatnya): salin file dari folder sementara ke `new` **tanpa menimpa** file yang sudah ada, tulis penanda bila belum ada, hapus folder sementara.

- [ ] **Step 1: Tulis test gagal** di `migrate.rs` (`#[cfg(test)]`, pakai `tempfile`):
  - `fresh_when_old_missing`: `migrate_dir(tmp/old, tmp/new)` == `Fresh`, `tmp/new/MARKER` ada, `mcp_done(new)` == true.
  - `copies_and_skips_locks`: old berisi `state.json`, `queue.json`, `heavy.slot1.lock`, `control.sock`, `localstorage/a.db` → `Copied { files: 3 }`; `new/state.json` sama isinya; `new/heavy.slot1.lock` dan `new/control.sock` tidak ada; `mcp_done(new)` == false; `old/state.json` masih ada.
  - `second_run_is_noop`: panggil dua kali → kedua `AlreadyDone`.
  - `existing_new_is_merged_without_overwrite`: `new/localstorage/a.db` sudah ada berisi "baru", old berisi "lama" → isi tetap "baru", `new/state.json` tersalin, penanda ada.
  - `leftover_temp_is_cleaned`: ada `tmp/new.migrating-999/x` → setelah migrasi folder itu hilang.
  - `concurrent_runs_one_result`: dua thread memanggil `migrate_dir` bersamaan → keduanya `Ok`, `new/state.json` ada, tidak ada folder `.migrating-*` tersisa.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib migrate`
  Expected: FAIL (modul belum ada).
- [ ] **Step 3: Implementasi** fungsi-fungsi di atas di `src-tauri/src/migrate.rs`. Penanda ditulis lewat file sementara + rename.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: 6 passed.
- [ ] **Step 5: Commit** `feat: modul migrasi folder data dari Herdr Shell`

### Task 2: Rename nama, identifier, dan binary

**Files:**
- Modify: `src-tauri/Cargo.toml` (package `adinverse-studio`, lib `adinverse_studio_lib`, bin `adinverse-studio`, bin `adinverse-studio-cli` → `src/bin/adinverse-studio-cli.rs`, bin shim `herdr-shell-cli` → `src/bin/herdr-shell-cli.rs`, `default-run = "adinverse-studio"`, description "Desktop GUI on top of the herdr terminal workspace server")
- Create: `src-tauri/src/bin/adinverse-studio-cli.rs` (isi = file CLI lama dengan crate baru)
- Modify: `src-tauri/src/bin/herdr-shell-cli.rs` (shim: cetak ke stderr `herdr-shell-cli sudah diganti adinverse-studio-cli; nama lama dihapus di rilis berikutnya.` lalu jalankan CLI yang sama)
- Modify: `src-tauri/tauri.conf.json` (`productName`, `identifier`, window `title`, `externalBin: ["binaries/adinverse-studio-cli", "binaries/herdr-shell-cli"]`, `bundle.linux.deb.conflicts` dan `replaces`: `["herdr-shell"]`)
- Modify: `scripts/prepare-cli.mjs`, `src-tauri/build.rs` (bangun dan siapkan kedua binary CLI)
- Modify: `src-tauri/src/control/mod.rs` (`APP_IDENTIFIER = "dev.adin.adinverse-studio"`, `pub const LEGACY_IDENTIFIER = "dev.adin.herdr-shell"`, prefiks pipe Windows `adinverse-studio-<user>`, `pub fn legacy_control_name(user: &str) -> Option<String>` = nama kontrol app lama: `<legacy_data_dir>/control.sock` atau pipe `herdr-shell-<user>`)
- Modify string: `src-tauri/src/main.rs`, `cli/args.rs` (`#[command(name = "adinverse-studio")]`), `cli/mod.rs`, `cli/heavy.rs` (`PREFIX = "[adinverse-studio heavy]"`), `app/tray.rs`, `app/mod.rs` + `mcp/tools.rs` (appname `adinverse-studio`), `app/registry.rs`, `queue/mod.rs`, `control/client.rs`, `control/server.rs`, `mcp/mod.rs` (serverInfo, nama binary CLI, perintah `claude mcp add`), `mcp/agents.rs` (`SERVER = "adinverse-studio"`, sufiks `.adinverse-studio.bak` / `.tmp`), `fs/table/*`, `src/lib/navigate.ts` (`FOCUS_TERMINAL = 'studio:focus-terminal'`), `src/App.svelte`, `src/components/SettingsDialog.svelte`, `src/components/McpInstallDialog.svelte`, `index.html`, `package.json` (`name`)
- Test: semua test yang menyebut nama lama di `src-tauri/src/**` dan `src-tauri/tests/*.rs` (`herdr_shell_lib` → `adinverse_studio_lib`, `CARGO_BIN_EXE_adinverse-studio-cli`)

**Interfaces:**
- Produces: crate `adinverse_studio_lib`; `control::LEGACY_IDENTIFIER`; `control::legacy_control_name(user) -> Option<String>`.

- [ ] **Step 1: Perbarui test yang ada ke nama baru** (ekspektasi string di `cli/args.rs`, `cli/heavy.rs`, `control/tests.rs` → `"adinverse-studio-u"`, `mcp/mod.rs`, `mcp/agents_tests.rs`, tes integrasi). Tambah test `control::tests::legacy_name_unix`: `legacy_control_name("u")` berakhir dengan `dev.adin.herdr-shell/control.sock` (non-Windows).
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib`
  Expected: FAIL di test yang menunggu nama baru.
- [ ] **Step 3: Terapkan rename** di file-file di atas.
- [ ] **Step 4: Verifikasi**
  - `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib` → PASS
  - `herdr-shell-cli heavy -- pnpm exec vitest run` → PASS
  - `grep -rnE 'herdr-shell|herdr_shell|Herdr Shell' src src-tauri/src src-tauri/tests src-tauri/tauri.conf.json src-tauri/Cargo.toml package.json index.html scripts` hanya menyisakan: konstanta legacy di `control/mod.rs` dan `migrate.rs`, `mcp/agents.rs` `LEGACY_SERVER` (Task 4), shim `src/bin/herdr-shell-cli.rs`, entri `herdr-shell-cli` di `externalBin`/`prepare-cli.mjs`/`build.rs`, dan `deb.conflicts/replaces`.
- [ ] **Step 5: Commit** `refactor: ganti nama Herdr Shell jadi Adinverse Studio`

### Task 3: Jalankan migrasi di GUI dan CLI

**Files:**
- Modify: `src-tauri/src/lib.rs` (`run()`), `src-tauri/src/control/mod.rs` (`cli_data_dir`), `src-tauri/src/cli/mod.rs` (`run`)
- Modify: `src-tauri/src/app/commands.rs` (command baru), `src/lib/api.ts`, `src/App.svelte`, `src/components/ErrorScreen.svelte` (pakai yang ada)
- Test: `src-tauri/src/migrate.rs` (unit), `src/lib/migration.test.ts`

**Interfaces:**
- Consumes: `migrate::migrate_dir`, `migrate::legacy_data_dir`, `control::legacy_control_name`, `control::request_timeout(name, Request::Ping, ..)`.
- Produces:
  - `pub enum Startup { Ready(Outcome), LegacyRunning }` dan `pub fn prepare(old: &Path, new: &Path, legacy_alive: impl Fn() -> bool) -> io::Result<Startup>` di `migrate.rs`: `LegacyRunning` hanya bila penanda belum ada **dan** `legacy_alive()` true.
  - Tauri command `migration_status() -> "ready" | "legacyRunning"` dan `migration_retry() -> "ready" | "legacyRunning"` (retry memanggil `prepare` lagi; bila `ready` frontend memanggil `restartApp()` yang ada).
  - `api.ts`: `migrationStatus()`, `migrationRetry()`.

- [ ] **Step 1: Tulis test gagal**
  - Rust `prepare_waits_for_legacy`: penanda belum ada, `legacy_alive = || true` → `LegacyRunning`, folder baru belum dibuat.
  - Rust `prepare_ignores_legacy_after_done`: penanda ada, `legacy_alive = || true` → `Ready(AlreadyDone)`.
  - Vitest `migration.test.ts`: dengan `invoke` di-mock `legacyRunning`, `App` menampilkan teks "Herdr Shell lama masih berjalan. Tutup dulu, lalu klik Coba lagi." dan tombol "Coba lagi"; klik dengan mock `ready` memanggil `restartApp`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib migrate` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/migration.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi**
  - GUI: `prepare` dipanggil di awal `run()` sebelum `tauri::Builder`; hasilnya disimpan di state. `LegacyRunning` → app tetap start, frontend menampilkan layar migrasi (ErrorScreen) sebelum memuat session.
  - CLI: `run()` memanggil `prepare` sebelum dispatch (kecuali `TableConvert`). `LegacyRunning` → stderr `Herdr Shell lama masih berjalan. Tutup dulu, lalu ulangi perintah ini.` dan exit 1.
  - `legacy_alive` = `Ping` ke `legacy_control_name` dengan timeout 500 ms.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: migrasi data otomatis saat pertama dibuka`

### Task 4: Migrasi entri MCP

**Files:**
- Modify: `src-tauri/src/mcp/agents.rs`, `src-tauri/src/mcp/agents_tests.rs`
- Modify: `src-tauri/src/lib.rs` (jalankan sekali di background setelah setup), `src-tauri/src/app/mod.rs` (notifikasi ringkas)

**Interfaces:**
- Consumes: `migrate::mcp_done`, `migrate::mark_mcp_done`, `Ctx`, `apply_one`, `detect_one`.
- Produces:
  - `pub const LEGACY_SERVER: &str = "herdr-shell";`
  - `Ctx` mendapat field `pub server: &'a str` (default `SERVER` di `Ctx::new`); `has_entry`, `edited_text`, probe `claude mcp get`/`codex mcp get`, dan remove memakai `ctx.server`.
  - `pub fn migrate_legacy(ctx_new: &Ctx, ctx_legacy: &Ctx) -> Vec<ChangeResult>`: untuk tiap agent yang entri `herdr-shell`-nya terdeteksi terpasang → pasang `adinverse-studio` dulu; hanya bila berhasil, hapus `herdr-shell`. Agent tanpa entri lama dilewati.

- [ ] **Step 1: Tulis test gagal** di `agents_tests.rs` (pakai `Fake` runner dan home sementara yang ada):
  - `migrates_claude_entry`: `claude mcp get herdr-shell` terpasang → urutan panggilan: `claude mcp add --scope user adinverse-studio -- {CMD} mcp`, lalu `claude mcp remove --scope user herdr-shell`; hasil `ok`.
  - `migrates_cursor_file`: `~/.cursor/mcp.json` berisi `herdr-shell` dan `other` → hasil berisi `adinverse-studio` dan `other`, tanpa `herdr-shell`; backup `.adinverse-studio.bak` dibuat sekali.
  - `keeps_old_when_new_fails`: add Claude gagal (exit 1) → tidak ada panggilan remove; hasil `ok: false` dengan pesan dari CLI.
  - `skips_agent_without_legacy`: tidak ada entri lama → tidak ada perubahan, tidak ada hasil untuk agent itu.
  - `unreadable_config_reported`: `~/.gemini/settings.json` rusak → hasil gagal untuk Gemini, agent lain tetap diproses.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib agents`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** `server` di `Ctx` dan `migrate_legacy`. Di GUI: bila `!mcp_done(data_dir)`, jalankan `migrate_legacy` di thread background setelah window tampil; tulis `mark_mcp_done` setelah semua agent diproses (gagal sebagian tetap ditandai selesai, hasil gagal masuk notifikasi). Notifikasi: judul `Pindah dari Herdr Shell`, isi `Data dan MCP (<daftar agent>) sudah dipindah. Herdr Shell lama boleh di-uninstall.` ditambah baris `Gagal: <agent> — <pesan>` bila ada.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: pindahkan entri MCP herdr-shell ke adinverse-studio`

### Task 5: Kredit herdr

**Files:**
- Modify: `README.md`, `src-tauri/src/cli/args.rs`, `src-tauri/src/herdr/binary.rs` (atau modul herdr yang memanggil binary), `src/components/SettingsDialog.svelte`
- Test: `src-tauri/src/cli/args.rs` (unit), `src/components/SettingsDialog.test.ts` (atau file test settings yang ada)

**Interfaces:**
- Produces:
  - `pub fn herdr_version() -> Option<String>`: jalankan `<herdr> --version` (timeout 2 s), ambil versi dari `herdr X.Y.Z`.
  - `pub fn version_text(bin: &str, app: &str, herdr: Option<&str>) -> String` → `"{bin} {app}\nengine: herdr {herdr}"`, atau `"engine: herdr tidak ditemukan"`.

- [ ] **Step 1: Tulis test gagal**
  - Rust `version_text_with_herdr`: `version_text("adinverse-studio-cli", "0.4.0-alpha.1", Some("0.8.0"))` == `"adinverse-studio-cli 0.4.0-alpha.1\nengine: herdr 0.8.0"`.
  - Rust `version_text_without_herdr`: `None` → baris kedua `engine: herdr tidak ditemukan`.
  - Vitest: Pengaturan punya bagian "Tentang" berisi `Adinverse Studio <versi>` dan `Engine: herdr 0.8.0` (versi dari `SessionView.version` yang di-mock), dengan tautan ke `https://herdr.dev`; tanpa session aktif tampil `Engine: herdr`.
- [ ] **Step 2: Jalankan, pastikan gagal** (`cargo test --lib version_text` dan vitest file settings, lewat `herdr-shell-cli heavy --`).
- [ ] **Step 3: Implementasi**
  - CLI: `parse_cli` menangani `--version`/`-V` sendiri (sebelum clap) dengan mencetak `version_text`.
  - README: baris kredit dari Global Constraints, ganti nama di seluruh README.
  - Pengaturan: bagian "Tentang" di akhir dialog, gaya mengikuti bagian lain.
- [ ] **Step 4: Jalankan test, pastikan lulus.**
- [ ] **Step 5: Commit** `feat: kredit herdr sebagai engine`

### Task 6: Dokumen, skrip rilis, dan versi

**Files:**
- Modify: `docs/install.md`, `docs/mcp.md`, `docs/manual-checklist.md`, `scripts/release-local.sh` (`REPO` default `Adin-bima/adinverse-studio`, judul `Adinverse Studio $VERSION`), `.github/workflows/release.yml` (nama rilis, nama exe, nama zip `adinverse-studio_${ver}_windows_x64_portable.zip`), `CHANGELOG.md`, `package.json` + `src-tauri/Cargo.toml` + `src-tauri/tauri.conf.json` (versi `0.4.0-alpha.1`), `src-tauri/tauri.conf.json` `bundle.windows.wix.version` (`0.4.0.1`)
- Tidak diubah: spec dan plan lama di `docs/superpowers/` (riwayat).

- [ ] **Step 1: Perbarui dokumen** ke nama baru; `docs/mcp.md` memakai `adinverse-studio-cli` dan server `adinverse-studio`, plus satu paragraf migrasi (entri lama dipindah otomatis; shim `herdr-shell-cli` satu rilis).
- [ ] **Step 2: CHANGELOG** bagian `0.4.0-alpha.1`: rename, migrasi data + MCP, kredit herdr, shim `herdr-shell-cli`, paket deb menggantikan `herdr-shell`.
- [ ] **Step 3: Verifikasi penuh**
  Run: `HEAVY="herdr-shell-cli heavy --" pnpm ci:local`
  Expected: vitest PASS, cargo test PASS, `tauri build --debug --no-bundle` sukses; `src-tauri/target/debug/adinverse-studio-cli --version` mencetak dua baris versi.
- [ ] **Step 4: Uji manual** (mesin pemilik): buka build debug sambil Herdr Shell lama berjalan → layar migrasi; tutup app lama → "Coba lagi" → app restart, session/queue/reminder lama tampil; `claude mcp list` menampilkan `adinverse-studio`, bukan `herdr-shell`.
- [ ] **Step 5: Commit** `docs: Adinverse Studio 0.4.0-alpha.1`

### Task 7: Rename repo GitHub (tindakan keluar, minta izin dulu)

- [ ] **Step 1: Tanya user** sebelum menjalankan. Setelah disetujui: `gh repo rename adinverse-studio --repo Adin-bima/herdr-shell`, lalu `git remote set-url origin git@github.com:Adin-bima/adinverse-studio.git`.
- [ ] **Step 2: Verifikasi**: `gh repo view Adin-bima/adinverse-studio --json name` → `{"name":"adinverse-studio"}`; `git fetch origin` sukses.
- [ ] **Step 3:** Rilis `0.4.0-alpha.1` lewat `scripts/release-local.sh` hanya saat user meminta rilis.
