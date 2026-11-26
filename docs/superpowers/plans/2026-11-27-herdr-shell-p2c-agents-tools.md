# Herdr Shell — Plan 2c: Pengingat, MCP bawaan, memory watcher, gerbang heavy, antrian task agent

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Binary app yang sama juga menjadi CLI dan MCP server untuk agent: `herdr-shell remind|reminders|heavy|queue|mcp`. GUI menembakkan pengingat tepat waktu (snooze/selesai), memantau memori mesin dan beban tiap session, menjaga gerbang kerja berat (2 slot), menjalankan antrian task agent dengan batas, dan bertanya lewat dialog "Batas tercapai" (dengan info swap) alih-alih diam-diam menunggu.

**Architecture:** `main.rs` memeriksa argv: tanpa subperintah → GUI (Tauri, `tauri-plugin-single-instance` mencegah GUI kedua); dengan subperintah → mode CLI tanpa window. CLI dan MCP bicara ke GUI lewat **control socket** lokal (crate `interprocess`, sudah dipakai; JSON per baris, request/response; koneksi terbuka = lease slot heavy). Tanpa GUI: CLI menulis `reminders.json` / `queue.json` di app data dengan file lock, dan `heavy` memakai lock file + sampel `sysinfo` sendiri. Di GUI: modul `reminders`, `memory` (sampler 2 s), `gate` (slot heavy + aturan batas), `queue` (scheduler) — semua logika keputusan berupa fungsi murni yang dites; event ke frontend untuk status bar, sidebar "Pengingat", panel "Antrian", dan dialog batas.

**Tech Stack:** Plan 1 + 2a, ditambah Rust `clap = "4.5.48"` (derive), `chrono = "0.4.42"` (waktu lokal), `sysinfo = "0.37.2"`, `rmcp = "0.8.5"` (fitur `server`, `transport-io`, `macros`) + `schemars` versi yang diminta `rmcp`, `tauri-plugin-single-instance = "2.3.4"`. File lock memakai `std::fs::File::lock` (stabil sejak Rust 1.89; CI sudah `stable`). Grafik memori = SVG buatan sendiri (tanpa paket chart). **Verifikasi versi** sebelum menambah: `cargo search <crate> --limit 1` untuk `clap`, `chrono`, `sysinfo`, `rmcp`, `tauri-plugin-single-instance`; **`rmcp` paling tidak pasti** (API makro `#[tool_router]`/`#[tool]` berubah antar versi 0.x) — baca README versi yang dipilih dan sesuaikan signature handler di Task 6, tanpa mengubah nama tool dan bentuk input/output.

**Spec:** `docs/superpowers/specs/2026-11-26-herdr-shell-design.md` (poin 15, 16)

**Prasyarat:** Plan 2a selesai (menu, palette `extra`, `toast`, `ConfirmDialog`, `updatePrefs`, allowlist). Plan 2b tidak dibutuhkan.

## Global Constraints

- **Lintas OS: Linux, macOS, Windows.** Control socket lewat `interprocess` local socket: nama `herdr-shell-<user>.sock` di app data (Unix) / `\\.\pipe\herdr-shell-<user>` (Windows) via `GenericNamespaced`/`GenericFilePath` sesuai OS — nama dirakit di satu fungsi `control_name()` yang dites. `sysinfo` untuk memori, swap, dan proses di 3 OS.
- Mode CLI/MCP **tidak membuat window dan tidak menginisialisasi Tauri**. stdout mode `mcp` hanya berisi pesan protokol MCP; log ke stderr.
- Format waktu `remind --at`: `HH:MM` (hari ini, atau besok bila sudah lewat), ISO lokal `2026-11-27T09:00`, relatif `+30m` / `+2h` / `+1h30m`. Pesan error waktu dalam bahasa Indonesia.
- Output CLI persis spec: `Pengingat dijadwalkan <tanggal jam>: <pesan>`; tanggal jam = `Jum 27 Nov 09:00` (nama hari/bulan Indonesia, tanpa locale OS).
- Konteks pane pembuat dari env `HERDR_WORKSPACE_ID`, `HERDR_TAB_ID`, `HERDR_PANE_ID` + nama session (`HERDR_SESSION` bila ada, selain itu dicari lewat `herdr session list` + socket yang memuat pane itu; tidak ketemu → tanpa session, klik notifikasi hanya membuka app).
- **Tidak ada proses yang dibunuh otomatis.** Swap tidak pernah dipakai untuk melewati batas otomatis; selalu keputusan user. Tanpa jawaban dialog → tetap tertahan.
- Proses CLI agent yang idle tidak dihitung sebagai beban (pane dengan `agent_status` `idle`/`done` → pohon prosesnya tidak dihitung).
- Angka default (semua bisa diubah, disimpan di `limits.json`): level OK ≥ 8 GB, TIGHT 6–8, LOW 4–6, CRITICAL < 4 (memori tersedia); heavy 2 slot (slot 1 pada OK/TIGHT, slot 2 hanya OK; `--expect` → tersedia ≥ expect + 4 GB); antrian: level OK, tersedia ≥ 6 GB, aktif < 2, jarak ≥ 120 s; status menunggu dicetak tiap 30 s; `wait_for_capacity.timeout_s` ≤ 600.
- Semua ikon Hugeicons; copy Indonesia persis spec ("Pengingat", "Terlewat · <jam>", "Tunda 10 menit", "Selesai", "Ubah waktu", "Hapus", "Batas tercapai", "Tahan dulu", "Lanjut sekali ini", "Naikkan batas…", "Memori kritis (<n> GB tersisa). PC bisa hang. Tetap jalankan?", "RAM tersedia <a> GB · swap kosong <b> GB", "Masih muat dengan swap (lebih lambat)", "menunggu keputusan user", "Antrian", "Jeda", "Lanjut", "Pasang MCP ke Claude Code"). Angka GB memakai koma desimal (`5,1 GB`).
- Teks di sidebar ("Pengingat") tidak pernah dipotong; judul task di panel Antrian utuh (wrap).
- File data app (`reminders.json`, `queue.json`, `limits.json`) ditulis atomik (`.tmp` + fsync + rename) di bawah lock `<file>.lock` (`File::lock`), dibaca toleran (rusak → kosong + file rusak disimpan sebagai `<file>.corrupt-<ts>`).
- **Keamanan memori mesin (wajib):** semua `cargo` / `pnpm` lewat `<ws>/run/heavy` dengan `CARGO_BUILD_JOBS=2`; cek `memstatus` dulu; **jangan pernah mengubah `[profile.*]` di `Cargo.toml`**; maks 2 agent paralel di worktree terpisah. Test yang memakai `sysinfo` atau proses nyata ringan (tidak menjalankan build di dalam test). Fitur `heavy` milik app ini **tidak** menggantikan `run/heavy` selama plan ini dibangun.
- Test scoped per task; build penuh hanya di Task 11.
- Commit diakhiri `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; tidak push kecuali diminta.

## Review Focus

1. CLI saat GUI mati vs hidup: hasil sama (pengingat tercatat sekali, tidak ganda); GUI start setelah jam lewat → "Terlewat · <jam>". Dua CLI bersamaan tidak merusak `reminders.json`. (Task 2, 3, 4)
2. Lease heavy: perintah yang di-kill / agent yang mati melepas slot (koneksi putus), tidak ada slot bocor; exit code dan stdout/stderr diteruskan persis. (Task 8)
3. Dialog batas: tanpa jawaban tetap tertahan; CRITICAL butuh konfirmasi kedua kecuali tanda swap; "Naikkan batas…" tersimpan dan langsung berlaku. (Task 9)
4. Scheduler tidak meluncurkan task lebih cepat dari jarak 120 s, tidak lebih dari 2 aktif, dan task selesai saat agent kembali `idle`/`done` tanpa `/exit`. (Task 10)
5. `herdr-shell mcp` tidak pernah menulis non-protokol ke stdout; tool error dikembalikan sebagai error MCP, bukan panic. (Task 6)

---

### Task 1: Spike + entry CLI

**Files:**
- Create: `src-tauri/src/cli/mod.rs`, `src-tauri/src/cli/args.rs`, `docs/spikes/2026-11-27-p2c-spikes.md`
- Modify: `src-tauri/src/main.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- Spike (dicatat di `docs/spikes/2026-11-27-p2c-spikes.md`, tanpa kode produk): (a) env apa yang diset herdr di pane (`env | grep HERDR` di pane session uji) → `HERDR_SESSION_ENV` = nama variabel session atau `none`; (b) hasil `workspace.create {cwd, focus:false}` dan `worktree.create` memuat `pane_id` awal? → `CREATE_RETURNS_PANE`; (c) `agent.start {name:"t", kind:"claude", pane_id}` di pane shell kosong → bentuk hasil dan status awal agent; `agent.prompt {target, text}` → `target` = pane_id atau nama agent → `PROMPT_TARGET`; (d) `pane.process_info` → `shell_pid` ada di 3 OS? (Linux dicek di sini; macOS/Windows dari checklist).
- `args.rs` (clap derive):
  - `pub enum Cmd { Remind(RemindArgs), Reminders, Heavy(HeavyArgs), Queue(QueueCmd), Mcp }`
  - `pub struct RemindArgs { #[arg(long)] pub at: Option<String>, #[arg(long)] pub title: Option<String>, #[arg(long)] pub cancel: Option<String>, pub message: Option<String> }` — `--cancel <id>` tanpa pesan; selain itu `--at` + pesan wajib.
  - `pub struct HeavyArgs { #[arg(long)] pub expect: Option<u64> /*MB*/, #[arg(last = true, required = true)] pub cmd: Vec<String> }`
  - `pub enum QueueCmd { Add { #[arg(long)] title: String, #[arg(long)] prompt: String, #[arg(long)] session: String, #[arg(long)] cwd: String, #[arg(long)] branch: Option<String>, #[arg(long, default_value = "claude")] agent: String }, List, Cancel { id: String } }`
  - `pub fn parse_cli(argv: &[String]) -> Option<Cmd>` — `None` bila argv[1] bukan salah satu subperintah (GUI; argv tambahan dari OS/autostart diabaikan).
- `main.rs`: `match cli::parse_cli(&argv) { Some(cmd) => std::process::exit(cli::run(cmd)), None => herdr_shell_lib::run() }`. `cli::run` membuat runtime tokio `current_thread` sendiri.

- [ ] **Step 1: Spike** — jalankan (a)–(d) di session uji `hs-p2c` (stop + delete setelahnya); tulis konstanta.
- [ ] **Step 2: Test gagal**

```rust
#[test] fn gui_when_no_subcommand() {
    assert!(parse_cli(&argv(&["herdr-shell"])).is_none());
    assert!(parse_cli(&argv(&["herdr-shell", "--minimized"])).is_none());
}
#[test] fn remind_and_heavy_parse() {
    match parse_cli(&argv(&["herdr-shell", "remind", "--at", "+30m", "cek build"])) {
        Some(Cmd::Remind(a)) => { assert_eq!(a.at.as_deref(), Some("+30m")); assert_eq!(a.message.as_deref(), Some("cek build")); }
        _ => panic!() }
    match parse_cli(&argv(&["herdr-shell", "heavy", "--expect", "3000", "--", "pnpm", "test", "--run"])) {
        Some(Cmd::Heavy(h)) => { assert_eq!(h.expect, Some(3000)); assert_eq!(h.cmd, ["pnpm", "test", "--run"]); }
        _ => panic!() }
    assert!(matches!(parse_cli(&argv(&["herdr-shell", "queue", "cancel", "t1"])), Some(Cmd::Queue(QueueCmd::Cancel { .. }))));
}
```

- [ ] **Step 3: Gagal** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib cli::` → FAIL.
- [ ] **Step 4: Implementasi** — tambah `clap = { version = "4.5.48", features = ["derive"] }`; `cli::run` untuk subperintah yang belum ada mencetak `belum tersedia` ke stderr, exit 2.
- [ ] **Step 5: Lulus** → PASS.
- [ ] **Step 6: Commit** — `git add src-tauri docs/spikes && git commit -m "feat: CLI entry for herdr-shell subcommands"`

---

### Task 2: Waktu + penyimpanan pengingat

**Files:**
- Create: `src-tauri/src/reminders/mod.rs`, `src-tauri/src/reminders/when.rs`, `src-tauri/src/reminders/store.rs`, `src-tauri/src/datafile.rs`
- Modify: `src-tauri/Cargo.toml`

**Interfaces:**
- `when.rs`:
  - `pub fn parse_when(input: &str, now: chrono::DateTime<chrono::Local>) -> Result<chrono::DateTime<chrono::Local>, String>` — error: `"Format waktu tidak dikenal. Pakai HH:MM, 2026-11-27T09:00, atau +30m / +2h"`; waktu ISO yang sudah lewat → `"Waktu itu sudah lewat"`.
  - `pub fn format_id(dt: &chrono::DateTime<chrono::Local>) -> String` — `Jum 27 Nov 09:00` (hari: Min Sen Sel Rab Kam Jum Sab; bulan: Jan Feb Mar Apr Mei Jun Jul Agu Sep Okt Nov Des).
- `datafile.rs` (dipakai pengingat, antrian, batas):
  - `pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T` (rusak → simpan `.corrupt-<ts>`, kembalikan default)
  - `pub fn update_json<T: Serialize + DeserializeOwned + Default, R>(path: &Path, f: impl FnOnce(&mut T) -> R) -> std::io::Result<R>` — `File::lock` eksklusif pada `<path>.lock`, baca, ubah, tulis atomik.
- `store.rs`:
  - `pub struct Origin { pub session: Option<String>, pub workspace_id: Option<String>, pub tab_id: Option<String>, pub pane_id: Option<String> }`
  - `pub enum ReminderState { Active, Done }`
  - `pub struct Reminder { pub id: String, pub at: DateTime<Local>, pub message: String, pub title: Option<String>, pub origin: Origin, pub created: DateTime<Local>, pub state: ReminderState, pub fired: bool }` (serde camelCase; `at` RFC 3339 dengan offset)
  - `pub struct ReminderFile { pub reminders: Vec<Reminder> }`
  - `pub fn new_id(now: DateTime<Local>, existing: &[Reminder]) -> String` — `r` + base36 detik sejak epoch, sufiks `-2`, `-3` bila bentrok.
  - `pub fn add(file: &mut ReminderFile, r: Reminder)`, `pub fn cancel(file: &mut ReminderFile, id: &str) -> bool`, `pub fn snooze(file: &mut ReminderFile, id: &str, until: DateTime<Local>) -> bool` (`fired = false`), `pub fn complete(file: &mut ReminderFile, id: &str) -> bool`, `pub fn active(file: &ReminderFile) -> Vec<&Reminder>` (urut `at`).
  - `pub fn due(file: &ReminderFile, now: DateTime<Local>) -> Vec<(String /*id*/, bool /*missed*/)>` — aktif, belum `fired`, `at ≤ now`; `missed` = `now - at > 60 s`.
  - `pub fn origin_from_env(env: &HashMap<String, String>) -> Origin`.
- `pub const REMINDERS_FILE: &str = "reminders.json"`.

- [ ] **Step 1: Test gagal**

```rust
fn t(s: &str) -> DateTime<Local> { Local.from_local_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap()).unwrap() }
#[test] fn parses_formats() {
    let now = t("2026-11-27T10:00");
    assert_eq!(parse_when("09:00", now).unwrap(), t("2026-11-28T09:00"));
    assert_eq!(parse_when("10:30", now).unwrap(), t("2026-11-27T10:30"));
    assert_eq!(parse_when("+30m", now).unwrap(), t("2026-11-27T10:30"));
    assert_eq!(parse_when("+1h30m", now).unwrap(), t("2026-11-27T11:30"));
    assert_eq!(parse_when("2026-11-28T09:00", now).unwrap(), t("2026-11-28T09:00"));
    assert_eq!(parse_when("2026-11-26T09:00", now).unwrap_err(), "Waktu itu sudah lewat");
    assert!(parse_when("besok pagi", now).is_err());
}
#[test] fn formats_indonesian() { assert_eq!(format_id(&t("2026-11-27T09:00")), "Jum 27 Nov 09:00"); }
#[test] fn due_and_missed() { /* at 09:00 now 09:00:30 → (id,false); now 09:05 → (id,true); fired → none; Done → none */ }
#[test] fn snooze_rearms() { /* fired=true → snooze(+10m) → fired=false, at updated */ }
#[test] fn concurrent_updates_keep_all() {
    /* 8 threads each update_json add 1 reminder to same tempdir file → 8 reminders, valid JSON */
}
#[test] fn corrupt_file_is_kept_aside() { /* write "{oops" → read_json default; a *.corrupt-* file exists */ }
```
(2026-11-27 adalah hari Jumat; sesuaikan nama hari di test bila tanggal berbeda.)

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (tambah `chrono = { version = "0.4.42", default-features = false, features = ["clock", "serde", "std"] }`) → **Step 4: Lulus** — `heavy cargo test --lib reminders:: datafile::` (dengan `CARGO_BUILD_JOBS=2`).
- [ ] **Step 5: Commit** — `git add src-tauri && git commit -m "feat: reminder time parsing and locked reminder store"`

---

### Task 3: Control socket GUI ↔ CLI + single instance

**Files:**
- Create: `src-tauri/src/control/mod.rs`, `src-tauri/src/control/proto.rs`, `src-tauri/src/control/server.rs`, `src-tauri/src/control/client.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/cli/mod.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- `proto.rs` (JSON per baris, tag `cmd`, camelCase):
  - `pub enum Request { Ping, Remind { at: DateTime<Local>, message: String, title: Option<String>, origin: Origin }, ListReminders, CancelReminder { id: String }, Notify { title: String, body: Option<String> }, MemoryStatus, HeavyAcquire { expect_mb: Option<u64>, label: String }, WaitCapacity { expect_mb: u64, timeout_s: u64 }, QueueAdd(TaskSpec), QueueList, QueueCancel { id: String } }`
  - `pub enum Reply { Ok, Pong { version: String }, Reminder(Reminder), Reminders(Vec<Reminder>), Memory(MemoryStatus), Waiting { reason: String, awaiting_user: bool }, Granted { slot: u8 }, Denied { reason: String }, Task(QueuedTask), Tasks(Vec<QueuedTask>), Error { message: String } }` — `HeavyAcquire`/`WaitCapacity` membalas nol atau lebih `Waiting` lalu satu `Granted`/`Denied`; koneksi `HeavyAcquire` tetap terbuka selama perintah jalan (lease), tutup = lepas slot.
  - (`MemoryStatus`, `TaskSpec`, `QueuedTask` didefinisikan di Task 7 dan 10; di task ini cukup stub tipe kosong yang diisi kemudian.)
- `pub fn control_name(data_dir: &Path, user: &str) -> String` — Unix: `<data_dir>/control.sock`; Windows: `herdr-shell-<user>` (namespaced pipe).
- `server.rs`: `pub fn spawn_server(name: String, handler: Arc<dyn ControlHandler>) -> JoinHandle<()>`; `pub trait ControlHandler: Send + Sync { fn handle(&self, req: Request, out: ReplySink) -> BoxFuture<'_, ()>; }` (`ReplySink` mengirim satu atau lebih `Reply`). Socket basi (file ada, tidak ada listener) dihapus saat start.
- `client.rs`: `pub async fn connect(name: &str) -> Option<ControlConn>` (timeout 300 ms; `None` = GUI tidak jalan), `pub async fn request(conn: &mut ControlConn, req: &Request) -> Result<Reply, String>`, `pub async fn next_reply(conn: &mut ControlConn) -> Result<Reply, String>`.
- GUI: `tauri_plugin_single_instance::init(|app, _argv, _cwd| show_main_window(app))` (GUI kedua → fokus window pertama); `spawn_server` di `setup`.
- CLI `remind`: `parse_when` → `connect`: ada → `Request::Remind` → cetak `Pengingat dijadwalkan <format_id>: <pesan>` (+ `(id <id>)` di baris yang sama di akhir, agar agent bisa membatalkan); tidak ada → `update_json(reminders.json, add)` lalu cetak hal yang sama. `reminders` → daftar `<id>  <format_id>  <pesan>` per baris, kosong → `Tidak ada pengingat aktif`. `remind --cancel <id>` → `Pengingat <id> dihapus` atau exit 1 `Pengingat <id> tidak ditemukan`.

- [ ] **Step 1: Test gagal**

```rust
#[tokio::test] async fn request_reply_roundtrip_over_local_socket() {
    /* spawn_server di tempdir dengan handler palsu yang membalas Pong → connect + request(Ping) == Pong */
}
#[tokio::test] async fn no_gui_means_none_fast() { /* connect ke nama yang tidak ada → None dalam < 500 ms */ }
#[tokio::test] async fn lease_released_on_drop() { /* handler mencatat disconnect; drop ControlConn → handler melihat EOF */ }
#[test] fn cli_remind_without_gui_writes_file() {
    /* run_remind(env HERDR_PANE_ID=p1, data_dir temp, no server) → reminders.json berisi 1, origin.pane_id == "p1";
       output diawali "Pengingat dijadwalkan " */
}
#[test] fn control_name_per_os() { /* cfg(unix): ends_with("control.sock"); cfg(windows): == "herdr-shell-u" */ }
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (tambah `tauri-plugin-single-instance = "2.3.4"`; CLI memakai `dirs`/identifier app yang sama dengan Tauri untuk app data: `dirs::data_dir()/dev.adin.herdr-shell`, dites sama dengan `app.path().app_data_dir()` di live test) → **Step 4: Lulus** — `heavy cargo test --lib control:: cli::`.
- [ ] **Step 5: Commit** — `git add src-tauri && git commit -m "feat: control socket between CLI and GUI, single instance"`

---

### Task 4: Pengingat di GUI — penjadwal, notifikasi, sidebar

**Files:**
- Create: `src-tauri/src/reminders/scheduler.rs`, `src/components/RemindersList.svelte`, `src/components/ReminderForm.svelte`, `src/lib/reminders.ts`, `src/lib/reminders.test.ts`
- Modify: `src-tauri/src/app/mod.rs` (notifier), `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`, `src/components/Sidebar.svelte`, `src/components/CommandPalette.svelte`

**Interfaces:**
- `scheduler.rs`:
  - `pub struct ReminderService { path: PathBuf, notifier: Arc<dyn ReminderNotifier>, emitter: Arc<dyn Emitter>, wake: tokio::sync::Notify }`
  - `pub trait ReminderNotifier: Send + Sync { fn show(&self, r: &Reminder, missed: bool); }` — Linux `notify-rust` dengan aksi `snooze` ("Tunda 10 menit"), `done` ("Selesai"), `default` (klik → fokus origin); macOS/Windows `tauri-plugin-notification` (tanpa aksi; target disimpan sebagai `last_notified` seperti Plan 1, snooze/selesai lewat sidebar).
  - `pub fn spawn(self: Arc<Self>) -> JoinHandle<()>` — loop: `due(now)` → tandai `fired` → `show` (judul = `title` atau "Pengingat"; badan = pesan; `missed` → judul diawali `Terlewat · <HH:MM>`); tidur sampai `at` berikutnya atau `wake` (perubahan file / request), maks 60 s.
  - Saat start: semua due → ditembakkan dengan label terlewat.
  - Metode: `add`, `cancel`, `snooze(id, minutes)`, `complete(id)`, `reschedule(id, at)`; tiap perubahan → event `reminders-changed { reminders: Reminder[] }`.
- Command Tauri: `reminders_list`, `reminder_add(at: String, message: String, title: Option<String>)` (pakai `parse_when`), `reminder_cancel(id)`, `reminder_snooze(id, minutes: u32)`, `reminder_complete(id)`, `reminder_reschedule(id, at: String)`.
- `ControlHandler` GUI meneruskan `Remind`/`ListReminders`/`CancelReminder`/`Notify` ke `ReminderService` / notifier.
- Frontend: `reminders.ts` — `export function reminderRows(list: Reminder[], now: Date): { id: string; when: string; text: string; overdue: boolean }[]` (`when` format Indonesia sama dengan backend: `Jum 27 Nov 09:00`, hari ini → `Hari ini 09:00`, besok → `Besok 09:00`). Sidebar bagian "Pengingat" di bawah "Sedang jalan" (sembunyi bila kosong), teks utuh; klik kanan → Ubah waktu… (`ReminderForm` dengan input waktu format CLI) / Tunda 10 menit / Selesai / Hapus; klik item → fokus origin. Palette: "Buat pengingat…".

- [ ] **Step 1: Test gagal**

```rust
#[tokio::test(start_paused = true)] async fn fires_on_time_once() {
    /* fake notifier records; add reminder at now+90s; advance 89s → 0 shown; advance 2s → 1 shown, missed=false; advance 120s → still 1 */
}
#[tokio::test(start_paused = true)] async fn missed_on_start_labelled() { /* file with at = now-2h → on spawn shown with missed=true */ }
#[tokio::test(start_paused = true)] async fn snooze_fires_again_after_ten_minutes() { /* fire → snooze(10) → advance 600s → shown twice */ }
```
(waktu dinding diabstraksi lewat trait `Clock { fn now(&self) -> DateTime<Local> }` agar test bisa memajukan waktu.)
```ts
test('rows use Hari ini / Besok', () => {
  const now = new Date('2026-11-27T08:00:00');
  expect(reminderRows([rem('a', '2026-11-27T09:00:00'), rem('b', '2026-11-28T09:00:00')], now).map(r => r.when)).toEqual(['Hari ini 09:00', 'Besok 09:00']);
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy cargo test --lib reminders::` dan `heavy pnpm exec vitest run src/lib/reminders.test.ts`.
- [ ] **Step 5: Verifikasi manual** — dari pane agent: `herdr-shell remind --at +1m "cek build"` → baris konfirmasi; tutup window (tray) → notifikasi muncul tepat waktu, "Tunda 10 menit" bekerja, klik → pane pembuat fokus; matikan GUI, `remind --at +1m`, tunggu 2 menit, start GUI → "Terlewat · <jam>".
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: reminders scheduler, notifications with snooze, sidebar section"`

---

### Task 5: Memory watcher

**Files:**
- Create: `src-tauri/src/memory/mod.rs`, `src-tauri/src/memory/level.rs`, `src-tauri/src/memory/sampler.rs`, `src-tauri/src/memory/limits.rs`
- Modify: `src-tauri/src/app/registry.rs` (akses pane + status agent per session), `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/api.ts`, `src/components/StatusBar.svelte`

**Interfaces:**
- `limits.rs`: `pub struct Limits { pub ok_mb: u64 /*8192*/, pub tight_mb: u64 /*6144*/, pub low_mb: u64 /*4096*/, pub heavy_slots: u8 /*2*/, pub heavy_margin_mb: u64 /*4096*/, pub queue_max_active: u8 /*2*/, pub queue_min_avail_mb: u64 /*6144*/, pub queue_gap_s: u64 /*120*/ }` (Default = angka spec; serde camelCase, `#[serde(default)]`), `pub const LIMITS_FILE: &str = "limits.json"`.
- `level.rs`: `pub enum Level { Ok, Tight, Low, Critical }` (serde UPPERCASE), `pub fn level(avail_mb: u64, l: &Limits) -> Level`.
- `sampler.rs`:
  - `pub struct Sample { pub at_ms: u64, pub avail_mb: u64, pub total_mb: u64, pub swap_free_mb: u64, pub level: Level, pub sessions: Vec<SessionLoad> }`, `pub struct SessionLoad { pub session: String, pub rss_mb: u64, pub panes_counted: u32 }`
  - `pub fn tree_rss(sys: &sysinfo::System, root_pid: u32) -> u64` — jumlah RSS root + semua turunan (peta parent → children sekali per sampel).
  - `pub fn session_load(sys: &System, session: &str, panes: &[(u32 /*shell_pid*/, AgentStatus)]) -> SessionLoad` — pane dengan agent `idle`/`done` dilewati.
  - `pub struct MemoryStatus { pub sample: Sample, pub history: Vec<(u64 /*at_ms*/, u64 /*avail_mb*/)> }` (10 menit = 300 titik).
  - `pub fn spawn_sampler(reg: Arc<Registry>, emitter: Arc<dyn Emitter>, notifier: Arc<dyn Notifier>) -> (JoinHandle<()>, watch::Receiver<Sample>)` — tiap 2 s: `System::refresh_memory()` + `refresh_processes` (hanya proses, tanpa CPU/disk); `shell_pid` per pane dari `pane.process_info` di-cache per `pane_id` (diambil sekali saat pane baru, bukan tiap 2 s); emit `memory-sample`; masuk LOW/CRITICAL (transisi) → notifikasi desktop "Memori <LEVEL>: tersedia <n> GB".
- Status bar: `<a> GB · <LEVEL>` dengan warna level (OK hijau, TIGHT kuning, LOW oranye, CRITICAL merah + teks), tooltip beban per session.

- [ ] **Step 1: Test gagal**

```rust
#[test] fn levels_follow_limits() {
    let l = Limits::default();
    assert_eq!(level(9000, &l), Level::Ok); assert_eq!(level(7000, &l), Level::Tight);
    assert_eq!(level(5000, &l), Level::Low); assert_eq!(level(3000, &l), Level::Critical);
    assert_eq!(level(8192, &l), Level::Ok); assert_eq!(level(4096, &l), Level::Low);
}
#[test] fn tree_rss_counts_children_of_self() {
    /* spawn `sh -c 'sleep 5 & sleep 5'`; refresh; tree_rss(child pid) >= rss(child) and includes ≥2 descendants; kill */
}
#[test] fn idle_agent_panes_not_counted() { /* panes [(pid_a, Working), (pid_b, Idle)] → panes_counted 1 */ }
#[test] fn limits_file_partial_uses_defaults() { /* {"queueMaxActive":3} → other fields default */ }
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (tambah `sysinfo = { version = "0.37.2", default-features = false, features = ["system"] }`; cek nama fitur di versi terpasang) → **Step 4: Lulus** — `heavy cargo test --lib memory::`.
- [ ] **Step 5: Commit** — `git add src src-tauri && git commit -m "feat: memory watcher with levels, per-session load and status bar"`

---

### Task 6: MCP server `herdr-shell mcp` (pengingat + notify)

**Files:**
- Create: `src-tauri/src/mcp/mod.rs`, `src-tauri/src/mcp/tools.rs`, `docs/mcp.md`
- Modify: `src-tauri/src/cli/mod.rs`, `src-tauri/src/app/tray.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- `tools.rs` (logika tanpa rmcp, dites langsung):
  - `pub struct RemindInput { pub message: String, pub at: String, pub title: Option<String> }` (Deserialize + JsonSchema)
  - `pub async fn remind(input: RemindInput, ctx: &McpCtx) -> Result<serde_json::Value, String>` → `{ "id", "at": "<RFC3339>", "atText": "Jum 27 Nov 09:00" }`
  - `pub async fn list_reminders(ctx: &McpCtx) -> Result<Value, String>`, `pub async fn cancel_reminder(id: String, ctx: &McpCtx) -> Result<Value, String>`
  - `pub async fn notify(title: String, body: Option<String>, ctx: &McpCtx) -> Result<Value, String>` — GUI jalan → `Request::Notify`; tidak → kirim langsung dari proses ini (Linux `notify-rust`; macOS/Windows: `Err("GUI tidak jalan; notifikasi butuh Herdr Shell terbuka")`).
  - `pub struct McpCtx { pub data_dir: PathBuf, pub control: String, pub origin: Origin }` (origin dari env proses MCP = env pane agent).
  - Task 7/10 menambah `memory_status`, `wait_for_capacity`, `queue_task`, `list_queue`, `cancel_task` di file yang sama.
- `mod.rs`: server rmcp stdio: `pub async fn serve_stdio(ctx: McpCtx) -> Result<(), String>` — nama server `herdr-shell`, versi app; tool terdaftar dengan nama persis `remind`, `list_reminders`, `cancel_reminder`, `notify` dan deskripsi Indonesia singkat; error tool → `isError: true` dengan pesan; log hanya ke stderr.
- Tray: item "Pasang MCP ke Claude Code" → jalankan `claude mcp add --scope user herdr-shell -- <current_exe> mcp` lewat login shell (Linux/macOS) / langsung (Windows); hasil → toast/notifikasi ("MCP terpasang" atau pesan error + perintah manual).
- `docs/mcp.md`: baris konfigurasi Claude Code (perintah di atas), Codex (`~/.codex/config.toml` `[mcp_servers.herdr-shell] command = "<path>" args = ["mcp"]`), JSON generik (`{"mcpServers":{"herdr-shell":{"command":"<path>","args":["mcp"]}}}`), daftar tool + contoh.

- [ ] **Step 1: Test gagal**

```rust
#[tokio::test] async fn remind_tool_without_gui_writes_file() {
    let ctx = McpCtx { data_dir: tmp(), control: "nope".into(), origin: Origin { pane_id: Some("p1".into()), ..Default::default() } };
    let v = remind(RemindInput { message: "cek".into(), at: "+30m".into(), title: None }, &ctx).await.unwrap();
    assert!(v["id"].as_str().unwrap().starts_with('r'));
    assert_eq!(read_json::<ReminderFile>(&ctx.data_dir.join(REMINDERS_FILE)).reminders[0].origin.pane_id.as_deref(), Some("p1"));
}
#[tokio::test] async fn bad_time_is_tool_error() { assert!(remind(RemindInput { message: "x".into(), at: "nanti".into(), title: None }, &ctx()).await.is_err()); }
#[tokio::test] async fn stdio_initialize_and_list_tools() {
    /* jalankan serve_stdio di atas duplex pipe (tokio::io::duplex) bila rmcp mendukung transport generik,
       kirim initialize + tools/list → nama tool == [cancel_reminder, list_reminders, notify, remind] (urut) */
}
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** — tambah `rmcp` (versi terverifikasi, fitur `server`, `transport-io`, `macros`) dan `schemars` versi yang sama dengan dependensi rmcp; ikuti README rmcp untuk makro router. **Step 4: Lulus** — `heavy cargo test --lib mcp::`.
- [ ] **Step 5: Live check** — `printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}' '{"jsonrpc":"2.0","method":"notifications/initialized"}' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | src-tauri/target/debug/herdr-shell mcp` → dua respons JSON-RPC di stdout, tidak ada teks lain.
- [ ] **Step 6: Commit** — `git add src-tauri docs/mcp.md && git commit -m "feat: built-in MCP server for reminders and notify"`

---

### Task 7: Aturan batas + info swap (murni)

**Files:**
- Create: `src-tauri/src/gate/mod.rs`, `src-tauri/src/gate/rules.rs`

**Interfaces:**
- `pub enum Need { Heavy { expect_mb: Option<u64> }, QueueTask, Capacity { expect_mb: u64 } }`
- `pub struct GateState { pub heavy_in_use: u8, pub queue_active: u8, pub last_launch_ms: Option<u64>, pub paused: bool }`
- `pub enum Decision { Allow { slot: Option<u8> }, Hold { reason: HoldReason } }`
- `pub enum HoldReason { Level(Level), Slots { in_use: u8 }, MaxActive { active: u8 }, MinAvail { avail_mb: u64, need_mb: u64 }, Gap { wait_s: u64 }, Paused }` + `pub fn reason_text(r: &HoldReason) -> String` (contoh `"2 task aktif · tersedia 5,1 GB"`, `"slot heavy penuh (2/2)"`, `"memori CRITICAL"`, `"antrian dijeda"`).
- `pub fn decide(need: &Need, s: &Sample, g: &GateState, l: &Limits, now_ms: u64) -> Decision`:
  - CRITICAL → selalu `Hold(Level)` (antrian juga dijeda oleh pemanggil).
  - Heavy: slot 1 bebas pada OK/TIGHT; slot 2 hanya OK; `expect_mb` → butuh `avail ≥ expect + heavy_margin_mb`.
  - QueueTask: `paused` → Hold; level OK, `avail ≥ queue_min_avail_mb`, `queue_active < queue_max_active`, `now - last_launch ≥ queue_gap_s`.
  - Capacity: `avail ≥ expect + heavy_margin_mb` dan level bukan CRITICAL.
- `pub struct SwapInfo { pub avail_gb: f32, pub swap_free_gb: f32, pub fits_with_swap: bool }`
- `pub fn swap_info(s: &Sample, need: &Need, l: &Limits) -> SwapInfo` — `fits_with_swap` = `swap_free ≥ 1 GB` dan `avail + swap_free ≥ kebutuhan + 4 GB` (kebutuhan = `expect_mb` atau `queue_min_avail_mb`).
- `pub fn override_confirms(level: Level, swap: &SwapInfo) -> u8` — jumlah konfirmasi untuk "Lanjut sekali ini": CRITICAL tanpa swap → 2; CRITICAL dengan `fits_with_swap` → 1; lainnya → 1.
- `pub fn gb(mb: u64) -> String` — `5,1 GB` (koma desimal, 1 angka).

- [ ] **Step 1: Test gagal**

```rust
#[test] fn heavy_slots_by_level() {
    let l = Limits::default();
    assert!(matches!(decide(&Need::Heavy{expect_mb:None}, &sample(7000), &gs(0,0), &l, 0), Decision::Allow{slot:Some(1)}));
    assert!(matches!(decide(&Need::Heavy{expect_mb:None}, &sample(7000), &gs(1,0), &l, 0), Decision::Hold{reason:HoldReason::Slots{..}}));
    assert!(matches!(decide(&Need::Heavy{expect_mb:None}, &sample(9000), &gs(1,0), &l, 0), Decision::Allow{slot:Some(2)}));
    assert!(matches!(decide(&Need::Heavy{expect_mb:Some(6000)}, &sample(9000), &gs(0,0), &l, 0), Decision::Hold{reason:HoldReason::MinAvail{..}}));
    assert!(matches!(decide(&Need::Heavy{expect_mb:None}, &sample(3000), &gs(0,0), &l, 0), Decision::Hold{reason:HoldReason::Level(Level::Critical)}));
}
#[test] fn queue_gap_and_max_active() {
    let l = Limits::default();
    let g = GateState { heavy_in_use: 0, queue_active: 1, last_launch_ms: Some(0), paused: false };
    assert!(matches!(decide(&Need::QueueTask, &sample(10000), &g, &l, 60_000), Decision::Hold{reason:HoldReason::Gap{wait_s:60}}));
    assert!(matches!(decide(&Need::QueueTask, &sample(10000), &g, &l, 120_000), Decision::Allow{..}));
    assert!(matches!(decide(&Need::QueueTask, &sample(10000), &GateState{queue_active:2, ..g}, &l, 999_999), Decision::Hold{reason:HoldReason::MaxActive{active:2}}));
}
#[test] fn swap_hint_and_confirms() {
    let l = Limits::default();
    let s = sample_swap(3000, 8000);
    let si = swap_info(&s, &Need::Heavy{expect_mb:Some(2000)}, &l);
    assert!(si.fits_with_swap); assert_eq!(override_confirms(Level::Critical, &si), 1);
    let si2 = swap_info(&sample_swap(3000, 500), &Need::Heavy{expect_mb:Some(2000)}, &l);
    assert!(!si2.fits_with_swap); assert_eq!(override_confirms(Level::Critical, &si2), 2);
}
#[test] fn reason_text_indonesian() { assert_eq!(reason_text(&HoldReason::MaxActive{active:2}) , "2 task aktif"); assert_eq!(gb(5222), "5,1 GB"); }
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy cargo test --lib gate::`.
- [ ] **Step 5: Commit** — `git add src-tauri && git commit -m "feat: capacity gate rules with swap hint"`

---

### Task 8: Gerbang heavy — `herdr-shell heavy`, `wait_for_capacity`, `memory_status`

**Files:**
- Create: `src-tauri/src/gate/service.rs`, `src-tauri/src/cli/heavy.rs`
- Modify: `src-tauri/src/control/server.rs` (handler GUI), `src-tauri/src/mcp/tools.rs`, `src-tauri/src/mcp/mod.rs`

**Interfaces:**
- `service.rs` (GUI):
  - `pub struct GateService { state: Mutex<GateState>, waiters: Mutex<Vec<Waiter>>, limits: RwLock<Limits>, sample: watch::Receiver<Sample>, emitter: Arc<dyn Emitter> }`
  - `pub struct Waiter { pub id: String, pub label: String, pub need: Need, pub since_ms: u64, pub override_once: bool, pub asked: bool }`
  - `pub async fn acquire(&self, need: Need, label: String, out: ReplySink) -> Option<SlotGuard>` — `decide`; Hold → daftarkan waiter, kirim `Waiting { reason, awaiting_user }` segera dan tiap 30 s, emit `limit-reached` (sekali per waiter; Task 9 menampilkan dialog); evaluasi ulang tiap sampel baru atau jawaban user; `override_once` → Allow walau Hold (tidak pernah otomatis).
  - `SlotGuard` drop → `heavy_in_use -= 1` → evaluasi waiter berikutnya. Server menahan guard sampai koneksi lease putus.
  - `pub fn answer(&self, waiter_id: &str, a: LimitAnswer)`, `pub enum LimitAnswer { Hold, OverrideOnce, RaiseLimits(Limits) }` (`RaiseLimits` → simpan `limits.json`, berlaku seterusnya).
- `cli/heavy.rs`:
  - `pub async fn run_heavy(args: HeavyArgs, data_dir: &Path, control: &str) -> i32` — GUI jalan: `HeavyAcquire` → cetak tiap `Waiting` ke stderr sebagai `[herdr-shell heavy] menunggu: <reason>` (+ ` · menunggu keputusan user` bila `awaiting_user`), maks satu baris per 30 s; `Granted` → jalankan perintah (`std::process::Command`, stdio diwarisi, Windows tanpa shell, Unix tanpa shell: argv apa adanya) dengan koneksi tetap terbuka; exit code anak diteruskan (sinyal → 128+n di Unix). `Denied` → exit 75.
  - Tanpa GUI: `sysinfo` sampel sendiri + `File::try_lock` pada `heavy.slot1.lock` / `heavy.slot2.lock` di app data dengan aturan `decide` yang sama (tanpa dialog; menunggu + baris status tiap 30 s; lock dilepas saat proses keluar).
- MCP: `memory_status {}` → `{ level, availGb, swapFreeGb, sessions:[{session, rssGb}] }` (GUI wajib; tanpa GUI → sampel lokal tanpa beban per session); `wait_for_capacity { expect_mb, timeout_s }` → `timeout_s` dijepit ≤ 600; balas `{ granted: true }` atau `{ granted: false, reason }` saat timeout (tidak memegang slot; hanya menunggu kapasitas).

- [ ] **Step 1: Test gagal**

```rust
#[tokio::test(start_paused = true)] async fn slot_released_when_guard_dropped() {
    /* sample OK; acquire A → slot 1; acquire B (sample TIGHT) → Waiting; drop A → B Granted */
}
#[tokio::test(start_paused = true)] async fn waiting_line_every_30s_and_override() {
    /* sample CRITICAL; acquire → Waiting at t0, t30, t60; answer(OverrideOnce) → Granted */
}
#[tokio::test] async fn heavy_cli_passes_exit_code_and_output() {
    /* tanpa GUI, data_dir temp, sampel dipalsukan OK lewat env HERDR_SHELL_FAKE_AVAIL_MB (hanya cfg(test)/debug):
       run_heavy(["sh","-c","echo hi; exit 3"]) == 3 dan stdout "hi" */
}
#[tokio::test] async fn wait_for_capacity_times_out() { /* sample LOW, timeout 1 s → granted false + reason */ }
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy cargo test --lib gate:: cli::heavy mcp::`.
- [ ] **Step 5: Commit** — `git add src-tauri && git commit -m "feat: heavy gate with leases, CLI heavy, memory MCP tools"`

---

### Task 9: Dialog "Batas tercapai"

**Files:**
- Create: `src/components/LimitDialog.svelte`, `src/components/LimitsForm.svelte`, `src/lib/limits.ts`, `src/lib/limits.test.ts`
- Modify: `src-tauri/src/app/commands.rs` (`limit_answer`, `limits_get`, `limits_set`), `src-tauri/src/lib.rs`, `src/lib/api.ts`, `src/App.svelte`

**Interfaces:**
- Event `limit-reached { waiterId, label, reason, level, availGb, swapFreeGb, fitsWithSwap, confirms }`; juga notifikasi desktop "Batas tercapai" (klik → window + dialog).
- Command: `limit_answer(waiter_id: String, answer: "hold" | "override" | { raise: Limits })`, `limits_get() -> Limits`, `limits_set(l: Limits)`.
- `limits.ts`:
  - `export function dialogText(e: LimitEvent): { title: string; body: string; memory: string; swapNote: string | null }` — title "Batas tercapai", body `"Batas tercapai: <reason>. <label> menunggu."`, memory `"RAM tersedia <a> GB · swap kosong <b> GB"`, swapNote `"Masih muat dengan swap (lebih lambat)"` bila `fitsWithSwap`.
  - `export function overrideSteps(e: LimitEvent): ('confirm' | 'critical')[]` — `confirms === 2` → `['confirm', 'critical']`, selain itu `['confirm']`; langkah `critical` menampilkan "Memori kritis (<n> GB tersisa). PC bisa hang. Tetap jalankan?".
- `LimitDialog.svelte`: antrean dialog (satu per waiter, berurutan); tombol **Tahan dulu** (default, fokus awal), **Lanjut sekali ini**, **Naikkan batas…** (→ `LimitsForm`: maks aktif, min tersedia, jarak peluncuran, margin heavy, slot); menutup dialog (Esc) = Tahan dulu (tetap tertahan).

- [ ] **Step 1: Test gagal**

```ts
test('dialog text and swap note', () => {
  const t = dialogText(ev({ reason: '2 task aktif · tersedia 5,1 GB', label: 'Refactor sidebar', availGb: '5,1', swapFreeGb: '7,8', fitsWithSwap: true }));
  expect(t.body).toBe('Batas tercapai: 2 task aktif · tersedia 5,1 GB. Refactor sidebar menunggu.');
  expect(t.memory).toBe('RAM tersedia 5,1 GB · swap kosong 7,8 GB');
  expect(t.swapNote).toBe('Masih muat dengan swap (lebih lambat)');
});
test('critical without swap needs two confirmations', () => {
  expect(overrideSteps(ev({ level: 'CRITICAL', confirms: 2 }))).toEqual(['confirm', 'critical']);
  expect(overrideSteps(ev({ level: 'CRITICAL', confirms: 1 }))).toEqual(['confirm']);
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/limits.test.ts`; `CARGO_BUILD_JOBS=2 heavy cargo test --lib app::`.
- [ ] **Step 5: Commit** — `git add src src-tauri && git commit -m "feat: limit reached dialog with swap info"`

---

### Task 10: Antrian task agent (scheduler) + CLI/MCP queue + panel "Antrian"

**Files:**
- Create: `src-tauri/src/queue/mod.rs`, `src-tauri/src/queue/model.rs`, `src-tauri/src/queue/launch.rs`, `src-tauri/src/queue/scheduler.rs`, `src/components/QueuePanel.svelte`, `src/components/MemoryChart.svelte`, `src/lib/queue.ts`, `src/lib/queue.test.ts`
- Modify: `src-tauri/src/app/registry.rs` (`ALLOWED_METHODS` tidak berubah; scheduler memanggil API langsung di backend), `src-tauri/src/cli/mod.rs`, `src-tauri/src/mcp/tools.rs`, `src-tauri/src/mcp/mod.rs`, `src/lib/menus.ts` (aktifkan "Tambahkan ke antrian…"), `src/components/Sidebar.svelte`, `src/components/CommandPalette.svelte`

**Interfaces:**
- `model.rs`:
  - `pub struct TaskSpec { pub title: String, pub prompt: String, pub session: String, pub cwd: String, pub branch: Option<String>, pub agent: String /*default "claude"*/ }`
  - `pub enum TaskState { Queued, Launching, Active, Done, Failed { message: String }, Cancelled }`
  - `pub struct QueuedTask { pub id: String, pub spec: TaskSpec, pub state: TaskState, pub created: DateTime<Local>, pub launched: Option<DateTime<Local>>, pub finished: Option<DateTime<Local>>, pub workspace_id: Option<String>, pub pane_id: Option<String> }`
  - `pub struct QueueFile { pub tasks: Vec<QueuedTask>, pub paused: bool }`, `pub const QUEUE_FILE: &str = "queue.json"`.
  - `pub fn on_status(task: &mut QueuedTask, pane_status: AgentStatus, seen_working: &mut bool) -> bool` — `Active` + pernah `working`/`blocked` + sekarang `idle`/`done` → `Done`, return true (slot dilepas).
- `launch.rs`: `pub async fn launch(api: &dyn HerdrApi, spec: &TaskSpec) -> Result<(String /*workspace_id*/, String /*pane_id*/), String>` — `branch` → `worktree.create { branch, cwd, focus: false }`, selain itu `workspace.create { cwd, label: title, focus: false }`; pane awal dari hasil (atau `pane.list`/snapshot bila `CREATE_RETURNS_PANE = no`); `agent.start { name: <id task>, kind: agent, pane_id }`; `agent.prompt { target: PROMPT_TARGET, text: prompt }`. Trait `HerdrApi { async fn call(&self, session, method, params) }` agar dites dengan palsu.
- `scheduler.rs`: loop pada tiap sampel memori + event status pane + perubahan antrian: CRITICAL → `paused` otomatis + notifikasi (dilanjutkan user, tidak otomatis); task `Queued` pertama → `decide(QueueTask)` → Allow → `launch`; Hold → waiter `GateService` (dialog Task 9). Session task tidak terbuka/stopped → `Failed { "session <n> tidak jalan" }`.
- CLI: `queue add --title … --prompt … --session … --cwd … [--branch …] [--agent …]` → `Task <id> masuk antrian (posisi <n>)`; `queue list` → `<id>  <state>  <title>`; `queue cancel <id>` (hanya `Queued`; `Active` → pesan "task sedang jalan, hentikan agent-nya di pane"). Tanpa GUI → tulis `queue.json` (dijalankan saat GUI start).
- MCP: `queue_task { title, prompt, session?, cwd?, branch?, agent? }` (default session/cwd dari env pane), `list_queue {}`, `cancel_task { id }`.
- Panel "Antrian" (dibuka dari tombol di sidebar dan palette "Buka antrian"): daftar task antre/jalan/selesai, judul utuh, status + waktu; tombol Jeda/Lanjut antrian; "Ubah batas" (`LimitsForm`); `MemoryChart` = SVG polyline 10 menit dari `history` dengan garis ambang OK/TIGHT/LOW (label teks, bukan warna saja). Klik task aktif → fokus pane-nya.
- Menu space "Tambahkan ke antrian…" → form (judul, prompt, branch opsional; session/cwd = space itu).

- [ ] **Step 1: Test gagal**

```rust
#[tokio::test] async fn launch_with_branch_uses_worktree_then_agent() {
    let api = FakeApi::with(&[("worktree.create", json!({"workspace": {"workspace_id": "w9"}, "pane_id": "p9"}))]);
    let (w, p) = launch(&api, &spec_with_branch("fix-x")).await.unwrap();
    assert_eq!((w.as_str(), p.as_str()), ("w9", "p9"));
    assert_eq!(api.methods(), ["worktree.create", "agent.start", "agent.prompt"]);
}
#[test] fn task_done_after_working_then_idle() {
    let mut t = active_task(); let mut seen = false;
    assert!(!on_status(&mut t, AgentStatus::Idle, &mut seen));
    assert!(!on_status(&mut t, AgentStatus::Working, &mut seen));
    assert!(on_status(&mut t, AgentStatus::Done, &mut seen)); assert!(matches!(t.state, TaskState::Done));
}
#[tokio::test(start_paused = true)] async fn scheduler_respects_gap_and_max_active() {
    /* 3 task queued, sample OK 10 GB; t0 → 1 launched; t60 → still 1; t120 → 2; t240 → still 2 (max active) */
}
#[tokio::test(start_paused = true)] async fn critical_pauses_queue() { /* sample CRITICAL → paused=true, notifier called once */ }
```
```ts
test('queue rows order: active, queued, done; titles untouched', () => { /* queueRows(tasks) urutan dan judul panjang utuh */ });
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy cargo test --lib queue:: mcp::`; `heavy pnpm exec vitest run src/lib/queue.test.ts`.
- [ ] **Step 5: Verifikasi manual** — session uji `hs-p2c`: `herdr-shell queue add` 3 task kecil (prompt "balas OK lalu berhenti", agent `claude`) → task kedua baru jalan ≥ 120 s setelah pertama; ketiga menunggu sampai satu selesai; simulasi batas (`limits.json` `queueMinAvailMb` di atas memori tersedia) → dialog muncul, "Tahan dulu" menahan, "Lanjut sekali ini" meluncurkan.
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: agent task queue with scheduler, CLI/MCP queue tools and queue panel"`

---

### Task 11: Verifikasi akhir Plan 2c

**Files:**
- Modify: `docs/manual-checklist.md`, `docs/mcp.md`, `README.md` (bagian singkat "CLI dan MCP")

- [ ] **Step 1: Seluruh test + build (berurutan)**

```bash
<ws>/run/heavy pnpm exec vitest run
CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib
CARGO_BUILD_JOBS=2 <ws>/run/heavy pnpm tauri build --debug --no-bundle
```
Expected: PASS, build OK.

- [ ] **Step 2: Checklist manual** — Review Focus 1–5; `herdr-shell heavy -- sleep 600` lalu `kill -9` proses `herdr-shell` → slot kembali (status bar / `memory_status`); `herdr-shell mcp` dipasang lewat tray dan dipakai Claude Code untuk `remind` + `notify`. Catat per OS di `docs/manual-checklist.md`.
- [ ] **Step 3: Commit** — `git add docs README.md && git commit -m "docs: plan 2c checklist, MCP and CLI usage"`
