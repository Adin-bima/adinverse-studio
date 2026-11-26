# Herdr Shell — Plan 1: Fondasi + MVP

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikasi desktop Tauri yang membuka session herdr yang sudah ada atau baru sebagai tab, menampilkan space (dikelompokkan per repo worktree) dan agent di sidebar, tab herdr di atas pane, pane lewat client herdr asli di xterm.js, plus notifikasi dan tray.

**Architecture:** Backend Rust memegang semua I/O: klien socket API herdr (satu koneksi per request, satu koneksi stream untuk event), model state per session, PTY yang menjalankan `herdr --session <nama>`. Frontend Svelte hanya merender `SessionView` yang dikirim backend dan memanggil command Tauri. Pane tidak digambar GUI.

**Tech Stack:** Tauri 2, Rust (tokio, interprocess 2 (tokio), serde_json, portable-pty 0.9, shell-words 1, notify-rust 4, dirs 5, thiserror 2), Svelte 5 + Vite + TypeScript, Hugeicons (`@hugeicons/core-free-icons` 4.4.0 + `@hugeicons/svelte` 1.1.5, MIT), @xterm/xterm 5.5.0, @xterm/addon-fit 0.10.0, @xterm/addon-webgl 0.18.0, vitest, pnpm.

**Spec:** `docs/superpowers/specs/2026-11-26-herdr-shell-design.md`

Rencana lanjutan (bukan di sini): Plan 2 = klik kanan pane, semua menu konteks (rename/tutup space, stop session, hapus worktree dengan konfirmasi), rename, command palette, seen/unread + navigasi agent, preset layout, warna + branch, spike 5–6. Plan 3 = tear-off window + drag & drop.

## Global Constraints

- herdr ≥ 0.8.0, protocol 19. Beda protocol → tetap jalan + peringatan di status bar.
- **Lintas OS: Linux, macOS, Windows** (spec poin 13). Transport socket = crate `interprocess` local socket (Unix socket / named pipe), bukan `tokio::net::UnixStream`.
- Path socket selalu dari kolom socket `herdr session list`; folder config herdr = kolom directory session `default`. Jangan merakit `~/.config/herdr/...` di kode (boleh di test fixture).
- Spawn herdr: Linux/macOS lewat login shell; Windows langsung path `herdr.exe`. Shortcut: `Ctrl+Shift` (Linux/Windows), `Cmd+Shift` (macOS).
- Wire format (terverifikasi): JSON per baris. RPC = satu koneksi per request: kirim `{"id","method","params"}\n`, terima satu baris `{"id","result":{...}}` atau `{"id","error":{"code","message"}}`, server menutup koneksi. Stream: `events.subscribe` di koneksi sendiri; baris pertama `{"id","result":{"type":"subscription_started"}}`, lalu `{"event":"<nama>","data":{...}}` per baris.
- Subscription `pane.agent_status_changed` wajib `pane_id`; **jangan dipakai**. Status agent datang dari event global `pane.updated` (`data.pane.agent_status`).
- Status agent: `idle | working | blocked | done | unknown`. "Menunggu input" = `blocked`.
- GUI tidak pernah mengubah config herdr dan tidak memakai `HERDR_CONFIG_PATH` (spike: config berlaku per server, bukan per client). Sidebar dan tab bar TUI disembunyikan dengan **crop**: PTY client dibuat lebih besar dari area terlihat, lalu kolom/baris di luar `layout.area` dipotong secara visual (lihat Task 10).
- Setiap spawn herdr membuang semua env `HERDR_*` yang diwarisi (herdr menolak client bersarang).
- Label space dari herdr sudah terpotong di server (`…`); GUI menampilkan apa adanya dan tidak menambah potongan sendiri.
- Linux/macOS: semua spawn `herdr` lewat login shell: `$SHELL -lic 'exec <herdr> …'`. Binary dipanggil dengan path absolut (di zsh user, `herdr` adalah fungsi). Windows: path absolut `herdr.exe` langsung.
- Server session yang stopped/baru di-start oleh client sekali-pakai.
- Teks di sidebar tidak pernah dipotong: tanpa ellipsis, `overflow-wrap: anywhere`.
- Nama session baru: `^[a-z0-9-]+$`, unik terhadap `herdr session list`.
- Shortcut GUI hanya `Ctrl+Shift+…`; sisanya ke xterm.js.
- Semua ikon dari Hugeicons (stroke rounded; 16 px padat, 18 px tombol bar). Tanpa emoji/glyph teks sebagai ikon.
- Copy UI berbahasa Indonesia, persis seperti di spec (contoh: "+ Session", "Agent butuh kamu", "Sedang jalan", "Space lain", "Start dan attach").
- Commit tanpa footer atribusi AI tambahan selain yang diminta harness; tidak push kecuali diminta.

## Review Focus

1. Session di-stop dari TUI saat tab-nya terbuka di GUI → tab berubah `stopped`, panel "Start dan attach" muncul, tidak crash; start lagi → tersambung kembali. (Task 6, Task 9)
2. Session dengan 100+ space dan ~45 worktree → sidebar tetap responsif, cari menyaring instan, grup buka/tutup bekerja. (Task 7)
3. Grup repo tanpa checkout utama sebagai space (hanya worktree linked) → grup tetap tampil, header tetap bisa buka/tutup. (Task 7)
4. Output pane sangat deras (`yes`, log vitest) di tab session yang sedang tidak terlihat → UI tidak macet, tab lain tetap responsif. (Task 5, Task 12)
5. herdr tidak ditemukan atau socket menolak koneksi → layar error yang jelas ("herdr tidak ditemukan di PATH login shell"), bukan layar kosong. (Task 3, Task 9)

---

### Task 0: Prasyarat mesin (dijalankan user)

**Files:** —

Linux (mesin dev sekarang) di bawah. macOS: `xcode-select --install` + rustup. Windows: Microsoft C++ Build Tools + rustup (WebView2 bawaan Windows 11).

- [ ] **Step 1: User menjalankan instalasi (butuh sudo)**

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev build-essential libssl-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

- [ ] **Step 2: Verifikasi**

Run: `cargo --version && pkg-config --modversion webkit2gtk-4.1 && herdr --version`
Expected: tiga versi tercetak, herdr `0.8.0` atau lebih baru.

---

### Task 1: Spike — config client, fokus bersama, dua client, sumber judul

Spike menentukan konstanta yang dipakai Task 4 dan Task 7. Tidak ada kode produk.

**Files:**
- Create: `spikes/probe.py` (helper RPC/stream, Python stdlib saja)
- Create: `docs/spikes/2026-11-26-p1-spikes.md` (hasil)

**Interfaces:**
- Produces: di `docs/spikes/2026-11-26-p1-spikes.md`, bagian "Konstanta" berisi:
  - `SIDEBAR_HIDE_KEYS` (key TOML yang menyembunyikan sidebar di client),
  - `TAB_BAR_HIDE_KEY` (key TOML yang menyembunyikan tab bar TUI, atau `none`),
  - `FOCUS_FOLLOWS_API` (`yes|no`),
  - `TITLE_SOURCE` (`agents.terminal_title_stripped | panes.title | workspace.label`).

- [ ] **Step 1: Buat session uji sekali-pakai**

Run: `cd /tmp && herdr --session hs-spike` di terminal terpisah, buat 2 space dan 2 tab, lalu detach.
Expected: `herdr session list` menampilkan `hs-spike running`.

- [ ] **Step 2: Spike 1 — config hanya untuk client**

Buat `/tmp/hs-gui.toml` = salinan config user + `[ui] sidebar_start_collapsed = true`, `sidebar_collapsed_mode = "hidden"`. Jalankan `HERDR_CONFIG_PATH=/tmp/hs-gui.toml herdr --session hs-spike` di terminal A dan `herdr --session hs-spike` di terminal B.
Expected yang dicatat: A tanpa sidebar, B dengan sidebar. Cari juga key penyembunyi tab bar (`strings ~/.local/bin/herdr | grep -i tab_bar`; coba `tab_bar_position`, `hide_tab_bar_when_single_tab`). Catat hasil ke `SIDEBAR_HIDE_KEYS` dan `TAB_BAR_HIDE_KEY`. Jika config A tidak berpengaruh → catat fallback: kirim keybinding `toggle_sidebar` ke PTY setelah attach.

- [ ] **Step 3: Spike 2 — fokus lewat API**

Run: `python3 spikes/probe.py call hs-spike workspace.focus '{"workspace_id":"<id kedua>"}'`
Expected yang dicatat: kedua client pindah space → `FOCUS_FOLLOWS_API=yes`.

- [ ] **Step 4: Spike 3 — dua client beda ukuran**

Ubah ukuran terminal A jauh lebih kecil dari B, ketik di A lalu di B.
Expected yang dicatat: perilaku ukuran pane; lulus bila tidak crash dan tidak flicker terus-menerus.

- [ ] **Step 5: Spike 4 — sumber judul utuh**

Run: `python3 spikes/probe.py call work-23-nov session.snapshot '{}'` lalu bandingkan `workspaces[].label` yang berakhir `…` dengan `agents[].terminal_title_stripped` dan `panes[]` di space yang sama.
Expected yang dicatat: `TITLE_SOURCE`.

- [ ] **Step 6: Bersihkan dan commit**

```bash
herdr session stop hs-spike && herdr session delete hs-spike
git add spikes/probe.py docs/spikes/2026-11-26-p1-spikes.md
git commit -m "spike: herdr client config, focus, multi-client, title source"
```

---

### Task 2: Scaffold Tauri + Svelte

**Files:**
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/main.ts`, `src/App.svelte`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/build.rs`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `.gitignore`

- [ ] **Step 1: Generate**

Run: `pnpm create tauri-app@4 . --template svelte-ts --manager pnpm --yes` (di repo yang sudah ada; pertahankan `docs/`, `spikes/`).
Lalu: `identifier = "dev.adin.herdr-shell"`, `productName = "Herdr Shell"`, window `1440×900`, min `900×560`, `decorations: true`.

- [ ] **Step 2: Tambah dependensi**

`src-tauri/Cargo.toml`: `tauri = { version = "2", features = ["tray-icon"] }`, `tokio = { version = "1", features = ["full"] }`, `interprocess = { version = "2", features = ["tokio"] }`, `tauri-plugin-notification = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `portable-pty = "0.9"`, `shell-words = "1"`, `notify-rust = "4"` (hanya `[target.'cfg(target_os = "linux")'.dependencies]`), `dirs = "5"`, `thiserror = "2"`, dev: `tempfile = "3"`.
Frontend: `pnpm add @xterm/xterm@5.5.0 @xterm/addon-fit@0.10.0 @xterm/addon-webgl@0.18.0 @hugeicons/core-free-icons@4.4.0 @hugeicons/svelte@1.1.5 && pnpm add -D vitest@2`.
Tambah script `"test": "vitest run"`.

- [ ] **Step 3: Verifikasi build**

Run: `pnpm tauri build --debug --no-bundle && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: build sukses, test kosong lulus.

- [ ] **Step 4: Commit**

```bash
git add -A && git commit -m "chore: scaffold Tauri 2 + Svelte 5"
```

---

### Task 3: Klien herdr — binary, RPC, stream, daftar session

**Files:**
- Create: `src-tauri/src/herdr/mod.rs`, `src-tauri/src/herdr/error.rs`, `src-tauri/src/herdr/binary.rs`, `src-tauri/src/herdr/rpc.rs`, `src-tauri/src/herdr/stream.rs`, `src-tauri/src/herdr/sessions.rs`
- Test: inline `#[cfg(test)]` di tiap file; `src-tauri/tests/herdr_live.rs` (`#[ignore]`)

**Interfaces:**
- Produces:
  - `pub enum HerdrError { NotFound(String), Io(std::io::Error), Api { code: String, message: String }, Protocol(String), Timeout }` (impl `Display`, `Serialize` sebagai string)
  - `pub struct HerdrBin { pub path: PathBuf, pub shell: PathBuf }`
  - `pub fn resolve_bin() -> Result<HerdrBin, HerdrError>`
  - `impl HerdrBin { pub fn login_command(&self, args: &[&str], cwd: &Path) -> portable_pty::CommandBuilder }` — selalu `env_remove` setiap variabel `HERDR_*` milik proses saat ini.
  - `pub fn config_dir(sessions: &[SessionInfo]) -> Option<PathBuf>` — `dir` milik session `default`.
  - `pub async fn call(sock: &Path, method: &str, params: serde_json::Value) -> Result<serde_json::Value, HerdrError>` (mengembalikan isi `result`; timeout 5 s; koneksi lewat `interprocess::local_socket::tokio` — `to_fs_name::<GenericFilePath>()` dari path kolom socket, berlaku untuk Unix socket dan `\\.\pipe\…`)
  - `pub struct EventEnvelope { pub event: String, pub data: serde_json::Value }`
  - `pub enum StreamItem { Started, Event(EventEnvelope), Error { code: String, message: String } }`
  - `pub fn parse_stream_line(line: &str) -> Result<StreamItem, HerdrError>`
  - `pub enum SubMsg { Connected, Event(EventEnvelope), Disconnected }`
  - `pub const DEFAULT_SUBSCRIPTIONS: &[&str]` = `workspace.created, workspace.updated, workspace.renamed, workspace.moved, workspace.reordered, workspace.closed, workspace.focused, worktree.created, worktree.opened, worktree.removed, tab.created, tab.closed, tab.focused, tab.renamed, tab.moved, pane.created, pane.closed, pane.updated, pane.focused, pane.moved, pane.exited, layout.updated`
  - `pub fn spawn_subscription(sock: PathBuf, tx: tokio::sync::mpsc::UnboundedSender<SubMsg>) -> tokio::task::JoinHandle<()>` (reconnect backoff 250 ms ×2 sampai 5 s; kirim `Disconnected` sekali per putus)
  - `pub enum SessionStatus { Running, Stopped }`, `pub struct SessionInfo { pub name: String, pub status: SessionStatus, pub dir: PathBuf, pub socket: PathBuf }` (Serialize, `status` lowercase)
  - `pub fn parse_session_list(stdout: &str) -> Vec<SessionInfo>`
  - `pub async fn list_sessions(bin: &HerdrBin) -> Result<Vec<SessionInfo>, HerdrError>` (menjalankan `<path> session list` (tanpa `--plain`; flag itu tidak ada di 0.8.0))

- [ ] **Step 1: Tulis test yang gagal**

```rust
#[test] fn parses_session_list_plain() {
    let out = "name                 status   directory   socket\n\
               default              stopped  /h/.config/herdr  /h/.config/herdr/herdr.sock\n\
               work-23-nov       running  /h/s/work-23-nov /h/s/work-23-nov/herdr.sock\n";
    let v = parse_session_list(out);
    assert_eq!(v.len(), 2);
    assert_eq!(v[1].name, "work-23-nov");
    assert!(matches!(v[1].status, SessionStatus::Running));
    assert_eq!(v[1].socket, PathBuf::from("/h/s/work-23-nov/herdr.sock"));
}
#[test] fn parses_stream_started_event_and_error() {
    assert!(matches!(parse_stream_line(r#"{"id":"x","result":{"type":"subscription_started"}}"#).unwrap(), StreamItem::Started));
    match parse_stream_line(r#"{"data":{"type":"workspace_focused","workspace_id":"w3P"},"event":"workspace_focused"}"#).unwrap() {
        StreamItem::Event(e) => { assert_eq!(e.event, "workspace_focused"); assert_eq!(e.data["workspace_id"], "w3P"); }
        _ => panic!() }
    assert!(matches!(parse_stream_line(r#"{"id":"","error":{"code":"invalid_request","message":"m"}}"#).unwrap(), StreamItem::Error{..}));
}
#[test] fn config_dir_is_default_session_dir() {
    let v = parse_session_list(LIST_FIXTURE);
    assert_eq!(config_dir(&v), Some(PathBuf::from("/h/.config/herdr")));
}
#[test] fn parses_windows_pipe_socket() {
    let v = parse_session_list("name status directory socket\nwork running C:\\Users\\u\\AppData\\herdr\\sessions\\work \\\\.\\pipe\\herdr-work\n");
    assert_eq!(v[0].socket, PathBuf::from(r"\\.\pipe\herdr-work"));
}
#[cfg(unix)] #[test] fn login_command_quotes_and_sets_env() {
    let b = HerdrBin { path: "/x/herdr".into(), shell: "/bin/zsh".into() };
    std::env::set_var("HERDR_PANE_ID", "w1:p1");
    let c = b.login_command(&["--session", "a b"], Path::new("/tmp"));
    assert_eq!(c.get_env("HERDR_PANE_ID"), None);
    let argv: Vec<String> = c.get_argv().iter().map(|s| s.to_string_lossy().into()).collect();
    assert_eq!(argv[..2], ["/bin/zsh", "-lic"]);
    assert_eq!(argv[2], "exec /x/herdr --session 'a b'");
}
#[tokio::test] async fn rpc_error_maps_to_api_error() { /* UnixListener di tempdir membalas {"id":"1","error":{"code":"not_found","message":"no"}} → Err(HerdrError::Api{code:"not_found",..}) */ }
```

`src-tauri/tests/herdr_live.rs` (`#[ignore]`): start session `hs-test-<pid>` via `HerdrBin::login_command` di PTY, tunggu `call(.., "ping", {})` → `result.protocol == 19`, `session.snapshot` punya `workspaces`, lalu `session stop` + `session delete`.

- [ ] **Step 2: Jalankan, pastikan gagal**

Run: `cargo test --manifest-path src-tauri/Cargo.toml herdr::`
Expected: FAIL (fungsi belum ada).

- [ ] **Step 3: Implementasi**

`resolve_bin`: Windows → `where.exe herdr` baris pertama, `shell` = path `herdr.exe` itu sendiri dan `login_command` menjalankannya langsung (`#[cfg(windows)]`). Unix: `$SHELL` (fallback `/bin/sh`) `-lic 'whence -p herdr 2>/dev/null || type -P herdr 2>/dev/null'`, ambil baris terakhir yang diawali `/`; fallback `~/.local/bin/herdr` bila ada; selain itu `NotFound("herdr tidak ditemukan di PATH login shell")`. `parse_session_list`: lewati header, pisah per spasi, kolom 1–2 nama/status, kolom terakhir socket, sisanya directory. `call`: `tokio::net::UnixStream`, id = counter atomik, baca satu baris.

- [ ] **Step 4: Jalankan test**

Run: `cargo test --manifest-path src-tauri/Cargo.toml herdr:: && cargo test --manifest-path src-tauri/Cargo.toml --test herdr_live -- --ignored`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri && git commit -m "feat: herdr socket client, session list, login-shell command"
```

---

### Task 4: Start session

**Files:**
- Create: `src-tauri/src/herdr/start.rs`

**Interfaces:**
- Consumes: `HerdrBin`, `list_sessions`, `call` (Task 3).
- Produces:
  - `pub async fn ensure_running(bin: &HerdrBin, name: &str, cwd: &Path) -> Result<PathBuf /*socket*/, HerdrError>` — cari socket di `list_sessions`; `ping` sukses → selesai; selain itu spawn client sekali-pakai di PTY 80×24 (`login_command`), poll `list_sessions` + `ping` tiap 100 ms maks 10 s (session baru baru punya baris socket setelah server hidup), lalu kill client. Gagal → `Timeout`.
  - `pub fn validate_new_name(name: &str, existing: &[SessionInfo]) -> Result<(), String>` — pesan: `"Nama hanya boleh huruf kecil, angka, dan -"`, `"Session dengan nama ini sudah ada"`.

- [ ] **Step 1: Test gagal**

```rust
#[test] fn validates_names() {
    let ex = vec![SessionInfo{ name:"alpha".into(), status:SessionStatus::Running, dir:"/".into(), socket:"/s".into() }];
    assert!(validate_new_name("proj-27-nov", &ex).is_ok());
    assert_eq!(validate_new_name("Proj 27", &ex).unwrap_err(), "Nama hanya boleh huruf kecil, angka, dan -");
    assert_eq!(validate_new_name("alpha", &ex).unwrap_err(), "Session dengan nama ini sudah ada");
}
```
Live (`#[ignore]`) di `tests/herdr_live.rs`: `ensure_running(&bin, "hs-test-start-<pid>", tmp)` → `ping` sukses dan proses client sekali-pakai sudah tidak ada; server tetap `running` di `session list`; lalu stop + delete.

- [ ] **Step 2: Jalankan, gagal** — `cargo test --manifest-path src-tauri/Cargo.toml validates_names` → FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces.
- [ ] **Step 4: Jalankan, lulus** — test unit + `--ignored` live → PASS.
- [ ] **Step 5: Commit** — `git commit -am "feat: start herdr sessions"`

---

### Task 5: PtyHost

**Files:**
- Create: `src-tauri/src/pty/mod.rs`

**Interfaces:**
- Produces:
  - `pub struct PtyHost` (Send + Sync)
  - `pub fn PtyHost::spawn(cmd: CommandBuilder, cols: u16, rows: u16, on_data: Box<dyn Fn(Vec<u8>) + Send>, on_exit: Box<dyn Fn() + Send>) -> Result<PtyHost, HerdrError>`
  - `pub fn write(&self, data: &[u8]) -> Result<(), HerdrError>`, `pub fn resize(&self, cols: u16, rows: u16) -> Result<(), HerdrError>`, `pub fn kill(&self)`
  - `pub fn set_on_data(&self, on_data: Box<dyn Fn(Vec<u8>) + Send>)` (ganti tujuan output tanpa restart; dipakai saat frontend reload, dan Plan 3)

- [ ] **Step 1: Test gagal**

```rust
#[test] fn echoes_and_exits() { /* spawn `sh -c 'printf hi; read x; printf "<$x>"'`; tunggu "hi"; write "ok\n"; output berisi "<ok>"; on_exit terpanggil */ }
#[test] fn resize_reaches_child() { /* spawn `sh -c 'sleep 0.2; stty size'` 80x24, resize(100,30) segera → output "30 100" */ }
#[test] fn heavy_output_does_not_block_writer() { /* spawn `sh -c 'yes | head -c 20000000; read x; echo done'`; on_data hanya menghitung byte; write "\n" tetap berhasil < 1 s; output total ≥ 20_000_000 dan berisi "done" */ }
```

- [ ] **Step 2: Gagal** — `cargo test --manifest-path src-tauri/Cargo.toml pty::` → FAIL.
- [ ] **Step 3: Implementasi** — `portable_pty::native_pty_system()`; thread pembaca blocking, buffer 64 KiB, setiap chunk langsung ke `on_data` (tanpa antre di thread pembaca); writer di `Mutex`.
- [ ] **Step 4: Lulus** — PASS.
- [ ] **Step 5: Commit** — `git commit -am "feat: PTY host"`

---

### Task 6: Model session dari snapshot + event

**Files:**
- Create: `src-tauri/src/model/mod.rs`, `src-tauri/tests/fixtures/snapshot_small.json`, `src-tauri/tests/fixtures/snapshot_large.json`

**Interfaces:**
- Consumes: `EventEnvelope` (Task 3); `TITLE_SOURCE` (Task 1).
- Produces (semua `Serialize`, camelCase ke frontend):
  - `pub enum AgentStatus { Idle, Working, Blocked, Done, Unknown }`
  - `pub struct WorktreeInfo { checkout_path: String, is_linked_worktree: bool, repo_key: String, repo_name: String, repo_root: String }`
  - `pub struct Workspace { id, number: u32, label, agent_status: AgentStatus, active_tab_id, focused: bool, worktree: Option<WorktreeInfo> }`
  - `pub struct Tab { id, workspace_id, label: Option<String>, number: u32, pane_count: u32 }`
  - `pub struct Pane { id, tab_id, workspace_id, agent: Option<String>, agent_status: AgentStatus, title: Option<String>, focused: bool, cwd: Option<String> }`
  - `pub struct Rect { x: u16, y: u16, width: u16, height: u16 }`
  - `pub struct SessionView { name: String, protocol: u32, workspaces: Vec<Workspace>, tabs: Vec<Tab>, panes: Vec<Pane>, focused_workspace_id: Option<String>, focused_tab_id: Option<String>, focused_pane_id: Option<String>, layout_area: Option<Rect> }` — `layout_area` = `area` layout tab yang fokus (dari `snapshot.layouts`, atau `pane.layout` bila snapshot tidak memuatnya).
  - `pub fn SessionView::from_snapshot(name: &str, snapshot: &serde_json::Value) -> Result<SessionView, HerdrError>` (`snapshot` = isi `result.snapshot`)
  - `pub enum Applied { Updated, NeedsResync, Ignored }`
  - `pub fn SessionView::apply(&mut self, ev: &EventEnvelope) -> Applied` — di tempat: `workspace_focused`, `tab_focused`, `pane_focused`, `pane_updated` (status, title, focused), `layout_updated` (set `layout_area` dari `data.layout.area` bila `tab_id` = tab fokus). `*_created/closed/moved/reordered/renamed`, `worktree_*`, `workspace_updated` → `NeedsResync`. Lainnya `Ignored`.
  - `pub fn status_transitions(before: &SessionView, after: &SessionView) -> Vec<(String /*pane_id*/, AgentStatus, AgentStatus)>`

- [ ] **Step 1: Ambil fixture nyata**

Run: `python3 spikes/probe.py call work-23-nov session.snapshot '{}' > src-tauri/tests/fixtures/snapshot_large.json` (snapshot nyata terbesar yang ada; catat jumlah space dan worktree linked-nya sebagai `FIXTURE_WORKSPACES`, `FIXTURE_LINKED_WORKTREES`) dan satu snapshot kecil dari session uji. Ganti path rumah di fixture menjadi `/home/u`.

- [ ] **Step 2: Test gagal**

```rust
#[test] fn builds_view_from_large_snapshot() {
    let v = SessionView::from_snapshot("work-23-nov", &load("snapshot_large.json")).unwrap();
    // counts = exact values measured from the fixture when it was captured (Step 1); write them here
    assert_eq!(v.workspaces.len(), FIXTURE_WORKSPACES);
    assert_eq!(v.workspaces.iter().filter(|w| w.worktree.as_ref().is_some_and(|t| t.is_linked_worktree)).count(), FIXTURE_LINKED_WORKTREES);
}
#[test] fn pane_updated_changes_status_in_place() {
    let mut v = small();
    let ev = env("pane_updated", json!({"pane": {"pane_id": PANE, "agent_status": "blocked", "focused": true, "tab_id": TAB, "workspace_id": WS}}));
    assert!(matches!(v.apply(&ev), Applied::Updated));
    assert_eq!(v.panes.iter().find(|p| p.id == PANE).unwrap().agent_status, AgentStatus::Blocked);
}
#[test] fn structural_events_need_resync() {
    assert!(matches!(small().apply(&env("workspace_created", json!({}))), Applied::NeedsResync));
    assert!(matches!(small().apply(&env("tab_moved", json!({}))), Applied::NeedsResync));
}
#[test] fn layout_updated_sets_area() {
    let mut v = small();
    let ev = env("layout_updated", json!({"layout": {"area": {"x":36,"y":1,"width":281,"height":70}, "tab_id": v.focused_tab_id.clone().unwrap(), "panes": [], "splits": []}}));
    assert!(matches!(v.apply(&ev), Applied::Updated));
    assert_eq!(v.layout_area, Some(Rect{x:36,y:1,width:281,height:70}));
}
#[test] fn transitions_detected() { /* before working, after done → [(PANE, Working, Done)] */ }
```

- [ ] **Step 3: Gagal** — `cargo test --manifest-path src-tauri/Cargo.toml model::` → FAIL.
- [ ] **Step 4: Implementasi** — title pane = `agents[].terminal_title_stripped` bila ada (judul terminal agent saat ini), selain itu `None`.
- [ ] **Step 5: Lulus** — PASS.
- [ ] **Step 6: Commit** — `git add src-tauri && git commit -m "feat: session view model from snapshot and events"`

---

### Task 7: Logika sidebar di frontend (pure)

**Files:**
- Create: `src/lib/types.ts`, `src/lib/grouping.ts`, `src/lib/search.ts`, `src/lib/describe.ts`
- Test: `src/lib/grouping.test.ts`, `src/lib/search.test.ts`, `src/lib/describe.test.ts`, `src/lib/fixtures/view_large.json` (keluaran `SessionView` dari fixture besar, dibuat dengan `cargo test -- --nocapture dump_view` atau script kecil)

**Interfaces:**
- Consumes: bentuk `SessionView` (Task 6) — `types.ts` meniru persis (camelCase).
- Produces:
  - `export type SpaceGroup = { key: string; name: string; main?: Workspace; worktrees: Workspace[]; others: Workspace[] }` — grup repo: `key = repoKey`, `others = []`; grup non-git: `key = ""`, `name = "Space lain"`, `others` terisi.
  - `export function groupSpaces(ws: Workspace[]): SpaceGroup[]` — urutan grup = kemunculan pertama di `ws`; grup "Space lain" selalu terakhir; worktree urut sesuai urutan server.
  - `export function spaceDescription(ws: Workspace, view: SessionView): string` — judul pane agent di tab aktif space itu, lalu pane agent pertama di space, lalu `ws.label`.
  - `export function filterGroups(groups: SpaceGroup[], query: string, view: SessionView): SpaceGroup[]` — case-insensitive substring pada label, basename `checkoutPath`, dan `spaceDescription`; grup tanpa hasil dibuang; query kosong → `groups` apa adanya.
  - `export function agentsNeedingYou(views: SessionView[]): AgentRow[]` dan `export function agentsWorking(views: SessionView[]): AgentRow[]`, `type AgentRow = { session: string; workspaceId: string; paneId: string; description: string; spaceName: string }` — `blocked` → butuh kamu; `working` → sedang jalan.

- [ ] **Step 1: Test gagal**

```ts
test('groups worktrees under repo, main first, non-git last', () => {
  const g = groupSpaces(view_large.workspaces);
  const ar = g.find(x => x.name === 'repo-a')!;
  expect(ar.main?.worktree?.isLinkedWorktree).toBe(false);
  expect(ar.worktrees.length).toBeGreaterThanOrEqual(40);
  expect(g.at(-1)!.name).toBe('Space lain');
});
test('repo group without main checkout still exists', () => {
  const g = groupSpaces([wt('a', '/r/.git', true), wt('b', '/r/.git', true)]);
  expect(g[0].main).toBeUndefined(); expect(g[0].worktrees).toHaveLength(2);
});
test('search matches checkout basename and description, 150 spaces under 5ms', () => {
  const t = performance.now();
  const r = filterGroups(groupSpaces(view_large.workspaces), 'task-1', view_large);
  expect(performance.now() - t).toBeLessThan(5);
  expect(r.flatMap(x => x.worktrees).some(w => w.worktree!.checkoutPath.endsWith('fix-task-1-attachments-bulk-delete'))).toBe(true);
});
test('description uses agent title, else herdr label verbatim', () => {
  expect(spaceDescription(wsWithLabel('TASK-4 Dragging…'), viewWithAgentTitle('Progres laporan sebelum PC crash'))).toBe('Progres laporan sebelum PC crash');
  expect(spaceDescription(wsWithLabel('TASK-4 Dragging (moving position) option in Systm List…'), viewWithoutAgents())).toBe('TASK-4 Dragging (moving position) option in Systm List…');
});
test('blocked agents go to needing-you, working to working', () => { /* dua view, satu blocked satu working */ });
```

- [ ] **Step 2: Gagal** — `pnpm test src/lib` → FAIL.
- [ ] **Step 3: Implementasi**
- [ ] **Step 4: Lulus** — PASS.
- [ ] **Step 5: Commit** — `git add src/lib && git commit -m "feat: sidebar grouping, search, agent lists"`

---

### Task 8: Notifikasi (aturan) + shortcut (aturan)

**Files:**
- Create: `src-tauri/src/notify.rs`, `src/lib/shortcuts.ts`, `src/lib/shortcuts.test.ts`

**Interfaces:**
- Consumes: `AgentStatus`, `status_transitions` (Task 6).
- Produces:
  - `pub enum NotifyKind { NeedsInput, Finished }`
  - `pub fn decide(prev: AgentStatus, next: AgentStatus) -> Option<NotifyKind>` — `NeedsInput` bila `next == Blocked && prev != Blocked`; `Finished` bila `prev == Working && next ∈ {Idle, Done}`.
  - `pub fn suppress(window_focused: bool, pane_visible: bool) -> bool` — true hanya bila keduanya true.
  - `pub fn notification_text(kind: NotifyKind, session: &str, space: &str, desc: &str) -> (String /*title*/, String /*body*/)` — `NeedsInput` → `("Agent butuh kamu", "<session> › <space>\n<desc>")`; `Finished` → `("Agent selesai", sama)`.
  - TS: `export type Action = { kind: 'newSession' } | { kind: 'closeTab' } | { kind: 'gotoTab'; index: number } | { kind: 'nextTab' } | { kind: 'prevTab' } | { kind: 'search' } | { kind: 'nextWaiting' } | { kind: 'toggleSidebar' }`
  - `export function matchShortcut(e: Pick<KeyboardEvent,'key'|'code'|'ctrlKey'|'shiftKey'|'altKey'|'metaKey'>, platform: 'mac' | 'other'): Action | null` — `other`: `Ctrl+Shift` tanpa Alt/Meta; `mac`: `Meta+Shift` tanpa Ctrl/Alt: `T`, `W`, `Digit1..9` → `gotoTab(0..8)`, `PageDown`, `PageUp`, `F`, `A`, `B`. `Ctrl+Shift+C/V` → `null` (milik xterm).

- [ ] **Step 1: Test gagal**

```rust
#[test] fn rules() {
    use AgentStatus::*;
    assert_eq!(decide(Working, Blocked), Some(NotifyKind::NeedsInput));
    assert_eq!(decide(Blocked, Blocked), None);
    assert_eq!(decide(Working, Done), Some(NotifyKind::Finished));
    assert_eq!(decide(Idle, Done), None);
    assert!(suppress(true, true)); assert!(!suppress(true, false)); assert!(!suppress(false, true));
}
```
```ts
test('ctrl+shift only', () => {
  expect(matchShortcut(k('T', 'KeyT'), 'other')).toEqual({ kind: 'newSession' });
  expect(matchShortcut({ ...k('T', 'KeyT'), ctrlKey: false, metaKey: true }, 'mac')).toEqual({ kind: 'newSession' });
  expect(matchShortcut(k('T', 'KeyT'), 'mac')).toBeNull();
  expect(matchShortcut(k('!', 'Digit1'))).toEqual({ kind: 'gotoTab', index: 0 });
  expect(matchShortcut(k('C', 'KeyC'))).toBeNull();
  expect(matchShortcut({ ...k('T', 'KeyT'), altKey: true })).toBeNull();
  expect(matchShortcut({ key: 't', code: 'KeyT', ctrlKey: true, shiftKey: false, altKey: false, metaKey: false })).toBeNull();
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (cocokkan pakai `code`, bukan `key`, agar layout keyboard/shift tidak berpengaruh) → **Step 4: Lulus**
- [ ] **Step 5: Commit** — `git commit -am "feat: notification and shortcut rules"`

---

### Task 9: Backend app — registry session + command Tauri

**Files:**
- Create: `src-tauri/src/app/mod.rs`, `src-tauri/src/app/persist.rs`, `src-tauri/src/app/registry.rs`, `src-tauri/src/app/commands.rs`
- Modify: `src-tauri/src/lib.rs` (register state, commands, plugin)

**Interfaces:**
- Consumes: Task 3–6, Task 8.
- Produces:
  - `pub struct Persisted { pub open_tabs: Vec<String>, pub active: Option<String>, pub collapsed: HashMap<String, Vec<String>>, pub sidebar_width: u32, pub sidebar_open: bool }` di `app_data/state.json` (default `sidebar_width = 250`, `sidebar_open = true`); `load(&Path) -> Persisted` (file rusak/tidak ada → default), `save(&Path, &Persisted)` atomik (tulis `.tmp` lalu rename).
  - Command Tauri (nama persis, semua `async`, error dikirim sebagai string `HerdrError`):
    - `list_sessions() -> Vec<SessionInfo>`
    - `load_persisted() -> Persisted`, `save_persisted(p: Persisted)`
    - `attach(name: String, cols: u16, rows: u16, on_data: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>) -> ()` — `ensure_running` (cwd = `dir` session atau home), spawn `PtyHost` dengan `login_command(["--session", name], cwd)`, output dikirim sebagai `InvokeResponseBody::Raw`. Bila PtyHost session itu sudah ada → hanya `set_on_data` + `resize`. Lalu snapshot + `spawn_subscription`.
    - `detach(name: String)` — kill PTY, hentikan subscription. Server tidak disentuh.
    - `create_session(name: String, cwd: String)` — `validate_new_name` + `ensure_running`.
    - `stop_session(name: String)` — `<herdr> session stop <name>`.
    - `pty_write(name: String, data: String)`, `pty_resize(name: String, cols: u16, rows: u16)`
    - `herdr_call(name: String, method: String, params: serde_json::Value) -> serde_json::Value` — hanya bila `method ∈ ALLOWED_METHODS = ["workspace.focus","workspace.create","workspace.close","tab.focus","tab.create","tab.close","pane.focus","worktree.create","worktree.open","worktree.remove"]`; selain itu error `"method tidak diizinkan"`.
  - Event Tauri ke frontend: `session-view` `{ name, view: SessionView }`; `session-status` `{ name, status: "connecting" | "running" | "stopped" | "error", message?: string }`; `focus-target` `{ name, workspaceId, paneId }` (dari klik notifikasi).
  - Loop per session: terima `SubMsg`; `Applied::Updated` → emit view; `NeedsResync` → snapshot ulang dengan debounce 100 ms; `Disconnected` → emit `stopped` bila `ping` gagal; `Connected` setelah putus → snapshot + emit `running`. Transisi status → `notify::decide` → kirim notifikasi: Linux `notify-rust` (aksi `default` → emit `focus-target`, tampilkan + fokus window, `workspace.focus` + `pane.focus`); macOS/Windows `tauri-plugin-notification`, target disimpan sebagai `last_notified`, dan event aktivasi app (`RunEvent::Reopen` di macOS, fokus window di Windows) dalam 60 s setelah notifikasi membuka target itu.
  - Tidak ada polling `session list`. Status tab yang terbuka datang dari stream event (`Disconnected` + `ping` gagal = stopped). Daftar semua session hanya diambil saat panel `+ Session` dibuka dan saat app start (untuk memulihkan tab).

- [ ] **Step 1: Test gagal**

```rust
#[test] fn persisted_roundtrip_and_corrupt_file() { /* save→load sama; tulis "{oops" → load() == Persisted::default() */ }
#[test] fn disallowed_method_rejected() { assert!(check_method("server.stop").is_err()); assert!(check_method("workspace.focus").is_ok()); }
```
Live (`#[ignore]`): registry tanpa Tauri (`Registry::new(bin, app_data)` + callback emit ke `Vec`): `attach` session uji → ada emit `session-view` dengan ≥1 workspace; `herdr session stop` dari luar → emit `session-status stopped` dalam 3 s; `ensure_running` lagi → `running`.

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (`Registry` dipisah dari `AppHandle` lewat trait `Emitter` sendiri agar bisa dites) → **Step 4: Lulus** (unit + live)
- [ ] **Step 5: Commit** — `git commit -am "feat: session registry and Tauri commands"`

---

### Task 10: UI — tab session, panel + Session, TerminalHost, status bar

**Files:**
- Create: `src/lib/api.ts`, `src/lib/stores.ts`, `src/lib/crop.ts`, `src/lib/crop.test.ts`, `src/components/SessionTabs.svelte`, `src/components/NewSessionPanel.svelte`, `src/components/StoppedPanel.svelte`, `src/components/TerminalHost.svelte`, `src/components/StatusBar.svelte`, `src/components/ErrorScreen.svelte`, `src/theme.css`
- Modify: `src/App.svelte`

**Interfaces:**
- Consumes: command dan event Task 9; `matchShortcut` (Task 8).
- Produces: `api.ts` membungkus setiap command dengan nama yang sama (camelCase: `listSessions`, `attach`, `detach`, `createSession`, `stopSession`, `ptyWrite`, `ptyResize`, `herdrCall`, `loadPersisted`, `savePersisted`); `stores.ts`: `sessions`, `openTabs`, `active`, `views: Record<string, SessionView>`, `statuses`.

- [ ] **Step 1: Implementasi**
  - Font dibundel di `src/assets/fonts/` (IBM Plex Sans 400/500/600, JetBrains Mono 400/600, woff2, OFL) dan dimuat lewat `@font-face`; tanpa Google Fonts runtime.
  - Palet dan tipografi dari prototipe (`https://claude.ai/artifact/1QkC6s2pEoZdVbnwN1aYYp`, artboard "Layar utama"): latar `#121614`, chrome `#1a201d`, tab aktif `#2c3631`, garis `#2e3833`, teks `#dfe6e1`, redup `#9aa7a0`, ok `#4fbf86`, working `#6aa8f0`, warn `#e0b04a`; IBM Plex Sans (UI), JetBrains Mono (terminal/label kecil).
  - `SessionTabs`: hanya `openTabs`; titik status, nama, jumlah space, `×` (= `detach` + hapus dari `openTabs`); `+ Session`.
  - `NewSessionPanel`: "Buka session yang sudah ada" (session yang belum jadi tab, dengan status) + "Atau buat session baru" (nama, folder awal default = `dir` session aktif, pesan validasi inline). Tidak ada tab sama sekali → panel ini tampil.
  - `StoppedPanel`: "<nama> sedang berhenti", tombol "Start dan attach".
  - **Crop TUI chrome** (pengganti config per client): dari `view.layoutArea` dan ukuran PTY `ptyCols×ptyRows`, offset `left = area.x`, `top = area.y`, `right = ptyCols − (area.x + area.width)`, `bottom = ptyRows − (area.y + area.height)`. PTY di-resize ke `visibleCols + left + right` × `visibleRows + top + bottom`; elemen xterm digeser `−left·cellWidth`, `−top·cellHeight` di dalam container `overflow: hidden` seukuran area terlihat. Offset dihitung ulang tiap `layoutArea` berubah (TUI collapse sidebar, tab bar muncul/hilang). Sebelum `layoutArea` pertama datang: tanpa crop. Fungsi murni `cropFor(area, ptyCols, ptyRows, visibleCols, visibleRows) -> { left, top, right, bottom, ptyCols, ptyRows }` di `src/lib/crop.ts` dengan test vitest: area `{x:36,y:1,width:281,height:70}` pada PTY 317×72 dan terlihat 200×60 → `left 36, top 1, right 0, bottom 1, ptyCols 236, ptyRows 62`.
  - `TerminalHost`: satu instance xterm.js per tab yang pernah dibuka (disembunyikan dengan `hidden`, tidak dihancurkan); WebGL addon (fallback canvas bila gagal); `FitAddon` + `ResizeObserver` → `ptyResize` (debounce 50 ms); `onData` → `ptyWrite`; `attachCustomKeyEventHandler` mengembalikan `false` untuk `matchShortcut(e) !== null`; `scrollback: 0` (scrollback milik herdr). Channel data → `term.write(Uint8Array)`.
  - `StatusBar`: nama session, status socket, path checkout space aktif, `tab N · pane M fokus`, `herdr <versi> · protocol <n>`; protocol ≠ 19 → teks peringatan.
  - `ErrorScreen`: tampil bila `listSessions` gagal dengan `NotFound`, berisi pesan error dan perintah `herdr --version` untuk dicek.
  - Shortcut di `window` keydown: `matchShortcut(e, navigator.platform.startsWith('Mac') ? 'mac' : 'other')` → dispatch `Action`.

- [ ] **Step 2: Verifikasi manual**

Run: `pnpm tauri dev`
Expected: (a) panel + Session muncul pertama kali; (b) buka `work-23-nov` → hanya area pane TUI yang terlihat (sidebar dan tab bar herdr ter-crop), bisa diketik, klik mouse mengenai pane yang benar; di terminal biasa TUI yang sama tetap punya sidebar; (c) `Ctrl+Shift+T` membuka panel, `Ctrl+Shift+W` menutup tab dan `herdr session list` tetap `running`; (d) buat `hs-manual-test` di `/tmp` → tab baru; (e) restart app → tab yang sama terbuka lagi.

- [ ] **Step 3: Commit** — `git add -A && git commit -m "feat: session tabs, terminal host, status bar"`

---

### Task 11: UI — sidebar + bar tab herdr

**Files:**
- Create: `src/components/Sidebar.svelte`, `src/components/SpaceGroup.svelte`, `src/components/SpaceItem.svelte`, `src/components/AgentList.svelte`, `src/components/HerdrTabBar.svelte`, `src/components/WorktreeForm.svelte`
- Modify: `src/App.svelte`

**Interfaces:**
- Consumes: Task 7 (`groupSpaces`, `filterGroups`, `spaceDescription`, `agentsNeedingYou`, `agentsWorking`), `herdrCall` (Task 10), `Persisted.collapsed` / `sidebar_width`.

- [ ] **Step 1: Implementasi**
  - Sidebar lebar `Persisted.sidebar_width` (default 250, min 200, handle resize), urutan: kotak "Cari space" (fokus via `Ctrl+Shift+F`), "Space · <session>", grup, tombol `+ Space` / `+ Worktree`, "Agent butuh kamu", "Sedang jalan". Sidebar buka/tutup (spec poin 17): tombol ikon Hugeicons di kiri bar tab session (`aria-expanded`) dan `Ctrl+Shift+B`; tertutup = strip 22 px berisi titik agent `blocked` lalu `working`, klik strip membuka; badge "<n> butuh kamu" di bar tab session; status disimpan di `Persisted.sidebar_open` (tambahkan field ini, default `true`).
  - Header grup = `<button aria-expanded>` dengan ▾/▸, nama repo, "<n> worktree" (+ " · tertutup"). Tertutup: worktree disembunyikan, checkout utama tetap. "Space lain" tertutup: semua isi disembunyikan. Key collapse = `repoKey` (atau `""`), disimpan di `Persisted.collapsed[session]`. Query cari tidak kosong → abaikan collapse.
  - Penanda status per spec poin 22 (biru berdenyut = working, kuning + tebal = blocked, hijau = idle, lingkaran abu-abu kosong = tanpa agent/`unknown`; `done` hijau polos di Plan 1, cincin unread di Plan 2), tooltip berisi status dalam kata, filter "Semua · Aktif · Butuh kamu" di atas daftar space. Item space: titik status agent, nama (label; worktree → basename `checkoutPath`), badge `WT` untuk linked, deskripsi `spaceDescription` di baris kecil; semua teks wrap. Klik → `herdrCall(name, "workspace.focus", { workspace_id })`. Item aktif = `focusedWorkspaceId`.
  - `+ Space` → `workspace.create { cwd: <cwd space aktif>, focus: true }`. `+ Worktree` → `WorktreeForm` (branch, base opsional) → `worktree.create { branch, base, workspace_id: <space aktif>, focus: true }`; error API tampil di form.
  - Agent list lintas session terbuka; klik → aktifkan tab session, `workspace.focus`, `pane.focus`. `Ctrl+Shift+A` → agent `blocked` berikutnya (berputar).
  - `HerdrTabBar` (34 px) untuk space aktif: titik status, `<number> · <label>`, "<n> pane", `+ Tab` → `tab.create { workspace_id, focus: true }`; klik → `tab.focus`.

- [ ] **Step 2: Verifikasi manual** — di `work-23-nov`: grup `repo-a` berisi ≥40 worktree, buka/tutup lewat header, diingat setelah restart; cari "2718" menyisakan worktree TASK-1; pindah space di TUI terminal biasa → sorotan sidebar GUI ikut; deskripsi panjang wrap tanpa `…` buatan GUI.
- [ ] **Step 3: Commit** — `git commit -am "feat: sidebar with repo groups, search, agents; herdr tab bar"`

---

### Task 12: Tray, tutup-ke-tray, autostart, verifikasi akhir

**Files:**
- Create: `src-tauri/src/app/tray.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` (`tauri-plugin-autostart = "2"`)

**Interfaces:**
- Consumes: registry (Task 9).

- [ ] **Step 1: Implementasi**
  - Tray: ikon app, menu "Buka", "Jalankan saat login" (checkbox, default mati, `tauri-plugin-autostart`), "Keluar".
  - `CloseRequested` → `prevent_close` + `hide`. "Keluar" → `detach` semua session lalu `exit(0)`; server tidak di-stop.

- [ ] **Step 2: Verifikasi manual (performa + alur penuh)**
  1. Tutup window → app masih di tray; agent di session terbuka pindah ke `blocked` → notifikasi "Agent butuh kamu"; klik → window muncul di space/pane itu.
  2. Di pane tab session yang **tidak** aktif jalankan `yes | head -c 200000000`; selama berjalan pindah tab, ketik di tab lain, buka/tutup grup sidebar → tidak ada jeda yang terasa (> 200 ms).
  3. Memori: `ps -o rss= -p $(pgrep -f herdr-shell)` dengan 3 session terbuka → catat angka di `docs/spikes/2026-11-26-p1-spikes.md` bagian "Performa".
  4. "Keluar" dari tray → `herdr session list` menunjukkan session tetap `running`.
  5. Session di-stop dari terminal saat terbuka di GUI → tab abu-abu + "Start dan attach"; start → kembali normal.

- [ ] **Step 3: Seluruh test**

Run: `pnpm test && cargo test --manifest-path src-tauri/Cargo.toml && cargo test --manifest-path src-tauri/Cargo.toml -- --ignored`
Expected: semua PASS.

- [ ] **Step 4: Commit** — `git add -A && git commit -m "feat: tray, close-to-tray, autostart"`

---

### Task 13: CI lintas OS

**Files:**
- Create: `.github/workflows/ci.yml`, `docs/manual-checklist.md`

- [ ] **Step 1: Workflow**

Matrix `os: [ubuntu-22.04, macos-14, windows-2022]`; langkah: checkout, pnpm 9 + Node 20, Rust stable (`dtolnay/rust-toolchain@stable`), Linux saja: `sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`; lalu `pnpm install --frozen-lockfile`, `pnpm test`, `cargo test --manifest-path src-tauri/Cargo.toml`, `pnpm tauri build --debug --no-bundle`. Trigger: `pull_request` dan `workflow_dispatch` (bukan setiap push ke branch kerja; macOS runner mahal).

- [ ] **Step 2: Checklist manual per OS**

`docs/manual-checklist.md` = langkah verifikasi Task 10 Step 2, Task 11 Step 2, Task 12 Step 2, plus `cargo test -- --ignored`, dengan kolom Linux / macOS / Windows.

- [ ] **Step 3: Verifikasi**

Run: `gh workflow run ci.yml --ref feat/p1-foundation && gh run watch`
Expected: tiga job hijau.

- [ ] **Step 4: Commit** — `git add .github docs/manual-checklist.md && git commit -m "ci: cross-OS test and build matrix"`

---

### Task 14: Rilis lewat tag GitHub

**Files:**
- Create: `.github/workflows/release.yml`, `docs/install.md`, `README.md` (bagian Install)
- Modify: `src-tauri/tauri.conf.json` (`bundle.targets`, `bundle.icon`, `bundle.windows`, `bundle.macOS`)

**Interfaces:**
- Produces: push tag `v*` (contoh `v1.0.0`) → draft GitHub Release berisi:
  - Windows: `Herdr Shell_<ver>_x64-setup.exe` (NSIS installer), `Herdr Shell_<ver>_x64_en-US.msi`, `herdr-shell_<ver>_windows_x64_portable.zip` (isi: `herdr-shell.exe` + `README-portable.txt`; butuh WebView2, bawaan Windows 10/11).
  - Linux: `herdr-shell_<ver>_amd64.deb`, `herdr-shell_<ver>_amd64.AppImage`.
  - macOS: `Herdr Shell_<ver>_aarch64.dmg`, `Herdr Shell_<ver>_x64.dmg`.

- [ ] **Step 1: Bundle config**

`bundle.targets = ["nsis", "msi", "deb", "appimage", "dmg"]`; ikon dari `pnpm tauri icon src-tauri/icons/app-icon.png` (1024×1024); `bundle.linux.deb.depends = ["libwebkit2gtk-4.1-0", "libayatana-appindicator3-1"]`; versi app = `package.json` `version`, diselaraskan ke `tauri.conf.json` dan `Cargo.toml`.

- [ ] **Step 2: Workflow**

Trigger `push: tags: ['v*']`. Matrix: `ubuntu-22.04` (deb, AppImage), `windows-2022` (nsis, msi + portable zip), `macos-14` dengan `--target aarch64-apple-darwin` dan `--target x86_64-apple-darwin`. Pakai `tauri-apps/tauri-action@v0` dengan `tagName: ${{ github.ref_name }}`, `releaseName: Herdr Shell ${{ github.ref_name }}`, `releaseDraft: true`. Job Windows menambah langkah: zip `src-tauri/target/release/herdr-shell.exe` + `README-portable.txt` → upload ke release yang sama (`gh release upload`).
macOS default = **ad-hoc signing gratis**: `bundle.macOS.signingIdentity = "-"` (wajib agar build arm64 bisa dibuka). Signing berbayar tetap opsional lewat secrets: macOS `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` (notarize bila ada); Windows `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD`. Tanpa secrets build tetap jalan, tidak ditandatangani.

- [ ] **Step 3: `docs/install.md`**

Per OS: cara pasang tiap artefak; prasyarat herdr ≥ 0.8.0. macOS (ad-hoc signed, tidak di-notarize): buka app sekali, lalu System Settings › Privacy & Security › "Open Anyway" (macOS 15+; klik kanan › Open tidak lagi melewati Gatekeeper), atau `xattr -dr com.apple.quarantine "/Applications/Herdr Shell.app"`; alternatif build dari source (`pnpm install && pnpm tauri build`). Windows SmartScreen: More info › Run anyway. Ringkasan bagian macOS dan Windows juga ditaruh di `README.md` bagian "Install".

- [ ] **Step 4: Verifikasi**

Run: `git tag v0.1.0-rc.1 && git push origin v0.1.0-rc.1 && gh run watch` (setelah user setuju push tag)
Expected: draft release berisi ketujuh artefak di atas; `.deb` terpasang di mesin dev (`sudo apt install ./herdr-shell_*_amd64.deb`) dan aplikasinya membuka session herdr.

- [ ] **Step 5: Commit** — `git add .github/workflows/release.yml docs/install.md README.md src-tauri/tauri.conf.json && git commit -m "ci: tagged cross-OS release"`
