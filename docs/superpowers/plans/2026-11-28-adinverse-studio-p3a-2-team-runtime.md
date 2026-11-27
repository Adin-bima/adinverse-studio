# Adinverse Studio — Runtime Tim Persona (tim, asisten, pesan, siklus lapor, hook gate) — Implementation Plan (3a-2)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Cross-plan notes:**
- Payload `team-message` jadi struct `TeamMessageEvent` camelCase (`atMs`, bukan `at_ms`) dengan field `task` sejak Task 2/8 di sini; plan 3b hanya menambah tipe TS dan `onTeamMessage` (sebelumnya 3b mendefinisikan ulang struct Rust).
- Task 13: lease slot antrean berpersona tidak bisa "tanpa batas waktu" (`lease_slot` membatasi tunggu ke `MAX_LEASE_WAIT_S` = 600 dtk) — scheduler mengulang `lease_slot` per 600 dtk sampai dapat atau task dibatalkan.
- `TeamMode` TS (`'manual' | 'fullAuto'`) didefinisikan plan 3b Task 2; di sini `Team.mode` TS cukup `'manual'`.

**Goal:** Tim epic dan bugfix berjalan sebagai pane herdr (`claude --agent studio-<persona>`): orchestrator dan senior selalu menyala, asisten dibuat per tugas lewat `spawn_assistant` dengan slot `assistant:<bidang>`, pesan antar pane lewat `send_message` beramplop, siklus lapor → review → pensiun (plus pensiun otomatis 30 menit), triage FE/BE di tim bugfix, dan hook `PreToolUse` yang menolak perintah berat/browser tanpa gate.

**Architecture:** Modul baru `src-tauri/src/team/`: model dan file `teams.json` (murni), `TeamService` di GUI yang memegang tim, memanggil herdr lewat `HerdrApi`, membaca status pane lewat `PaneSource`, dan memegang slot asisten lewat API internal `GateService` (plan 2) dengan pemegang = pane asisten. Agent memanggil tool MCP baru → permintaan kontrol `Request::Team { holder, op }` → `TeamService`; identitas pemanggil selalu dari env pane (`LeaseHolder::from_origin`), tidak pernah dari argumen. Pemeriksaan umur laporan dan pane mati menumpang loop yang sudah ada (sampel memori + perubahan pane), tanpa polling baru. Event `teams-changed` dan `team-message` disiapkan untuk sidebar mode Studio (plan 3b); `TeamMode` dan rantai aturan hook disiapkan untuk full auto (plan 3c).

**Tech Stack:** Rust (Tauri 2, tokio, serde, clap), Svelte 5 + TypeScript, Vitest, cargo test.

**Spec:** `docs/superpowers/specs/2026-11-27-adinverse-studio-personas-design.md` — "Bagian 3 — Persona" (Tim per lingkup kerja, Siklus hidup, Pesan antar pane, Kelas kerja, Bentuk di Claude Code), "Keputusan setelah review builder" no. 1, 2, 4, 5, 7, "Risiko yang harus dicek di awal". **Di luar plan ini:** "Sidebar mode Studio" dan animasi pesan (plan 3b), "Mode otomatis"/full auto (plan 3c). Bergantung pada plan `2026-11-28-adinverse-studio-p2-gates.md` dan plan 3a-1 (`2026-11-28-adinverse-studio-p3a-1-persona-foundations.md`): `studio::personas`, `StudioSettings`, `TeamSettings`, `load_layer`, `config_dir_for`, `repo_key`, `CallerInfo`, `AppControl.caller_lookup`, `Reply::Json`, `cli::hook` (stub).

## Rulings

- Ruling: slot asisten diambil dengan pemegang = pane senior (pane asisten belum ada), lalu dipindah ke pane asisten dengan `reassign_lease` baru di `GateService` begitu pane dibuat — spec: tunggu slot dulu, baru buat pane; pemegang lease = pane — biaya: satu fungsi tambahan di buku lease plan 2.
- Ruling: lease `assistant:*` dikecualikan dari umur 15 menit; lepas hanya lewat pensiun, pane mati, tutup tim, atau restart GUI — asisten bisa bekerja lama tanpa memakai gate lain — biaya: lease asisten di session yang tidak terattach tertahan sampai GUI restart.
- Ruling: batas total asisten ditegakkan sebagai gate kedua `assistant:total`, diambil setelah `assistant:<bidang>` dengan urutan tetap (tidak ada siklus tunggu) — memakai antrean FIFO gate yang ada — biaya: asisten yang memegang slot bidang bisa menunggu total, menahan slot bidang selama itu.
- Ruling: batas asisten dari `STUDIO.md` (`limits`) dihitung per repo (checkout utama) dan menolak langsung `{spawned:false, reason}` alih-alih menunggu — gate global tidak tahu project — biaya: senior harus mencoba lagi sendiri.
- Ruling: setiap asisten mendapat space sendiri (`workspace.create`, atau `worktree.create` bila `branch` diisi) berlabel `<tim> · <id tugas>`; orchestrator dan senior berbagi satu space tim (orchestrator kiri, senior bertumpuk di kanan) — memakai jalur peluncuran antrean yang sudah teruji — biaya: sidebar ramai sampai plan 3b mengelompokkan per tim.
- Ruling: `CLAUDE_CONFIG_DIR` project dipasang dengan mengetik `export CLAUDE_CONFIG_DIR=<path>` + Enter di shell pane sebelum `agent.start` (`agent.start` tidak menerima env) — tanpa itu persona dari config dir lain tidak ditemukan — biaya: perintah terlihat di riwayat shell pane; ganti bila herdr menambah env di `agent.start`.
- Ruling: persona dijalankan dengan `agent.start {kind:"claude", args:["--agent","studio-<id>","--add-dir",<folder hasil>]}`; folder hasil tim di folder data app `teams/<session>/<tim>/`, tugas di `tasks/<id tugas>/` — repo project tidak boleh kemasukan file tooling — biaya: agent perlu `--add-dir` untuk menulis di sana (sudah diberikan).
- Ruling: `send_message` hanya dikirim saat penerima `idle` atau `done`; saat `working` atau `blocked` (dialog izin) pesan masuk kotak keluar Studio dan dikirim begitu status berubah — mitigasi risiko spec tanpa spike yang mengikat — biaya: pesan ke agent yang lama bekerja tertunda; kotak keluar hilang saat GUI restart (pengirim mendapat `queued:true`).
- Ruling: isi pesan maks 2000 karakter dan tidak boleh memuat `[studio ` — pesan panjang lewat path file (spec), dan amplop palsu di dalam isi ditolak — biaya: kutipan pesan lain harus diparafrasakan.
- Ruling: `report_task` adalah tool baru: asisten melapor lewat Studio, yang melepas slot `heavy`/`browser`/akun milik pane itu (`release_holder(.., false)`), menandai `review`, dan mengirim ringkasan + path ke senior — penegakan oleh Studio, bukan instruksi — biaya: asisten yang lapor lewat `send_message` biasa tidak memicu pelepasan (teks persona melarangnya).
- Ruling: penolakan senior terdeteksi dari `send_message` senior ke asisten miliknya yang berstatus `review` → status `revisi`, pewaktu 30 menit berhenti — spec: tolak = kirim catatan ke pane yang sama — biaya: pesan senior lain hal ke asisten berstatus review juga dihitung sebagai penolakan.
- Ruling: pensiun otomatis dan pane mati dicek di loop sampel memori + `PaneSource::changes`; pane mati hanya dideteksi untuk session terattach (grace 30 dtk setelah dibuat), sama seperti lease plan 2 — tanpa polling baru — biaya: asisten di session tidak terattach yang mati baru terdeteksi saat session dibuka.
- Ruling: `teams.json` menyimpan tim dan anggota; setelah GUI restart, slot asisten anggota hidup diambil ulang secara best-effort (tunggu 1 dtk), lewat batas diterima sampai ada yang pensiun — lease plan 2 tidak disimpan ke disk — biaya: sesaat bisa lebih banyak asisten dari batas.
- Ruling: hook hanya menegakkan aturan di pane herdr (`HERDR_PANE_ID` ada) yang folder kerjanya punya `STUDIO.md`; input hook rusak atau error internal = izinkan (fail-open) — hook tidak boleh membuat agent biasa macet — biaya: gate bisa dilewati bila Claude Code mengubah format input hook.
- Ruling: aturan browser = kata awal `playwright`, `playwright-cli`, `chromium`, `chromium-browser`, `google-chrome`, `google-chrome-stable`, `firefox`, atau `npx|bunx playwright`, `pnpm exec|dlx playwright`, plus `browser_commands` project; diizinkan bila dibungkus `heavy --gate browser` atau pane memegang lease `browser`; tanpa GUI → ditolak dengan pesan cara membuka app — spec: peluncuran browser tanpa gate ditolak — biaya: alat browser lewat MCP (bukan Bash) tidak tertangkap hook.
- Ruling: `queue_task` dengan `persona` hanya menerima persona asisten, memegang slot `assistant:<bidang>` + `assistant:total` (pemegang = pane task) dari peluncuran sampai task selesai — keputusan review no. 7 — biaya: task antrean berpersona bisa menunggu slot asisten lebih lama dari task biasa.
- Ruling: tim ditutup lewat palet ("Tutup tim …") dengan konfirmasi; "+ Tim" dan menu tim di sidebar ditambahkan plan 3b — plan ini tanpa UI sidebar — biaya: penutupan tim kurang terlihat sampai plan 3b.
- Ruling: mode asisten per bidang di `team.json` `assistantModes` (`pane` | `subagent`, peta jarang, tidak ada = `pane`), dibaca setiap `spawn_assistant` (Task 14) — permintaan pemilik; bawaan pane menjaga perilaku Task 7 — biaya: Riset dan Penulis product berbagi satu mode.
- Ruling: mode subagent tetap lewat `spawn_assistant`, yang menjawab `{spawned:false, mode:"subagent", subagent_type:"studio-<persona>", task_id, results_dir, prompt}` tanpa pane; senior lalu memanggil tool `Agent` — satu pintu untuk pemeriksaan peran/bidang/persona, id tugas, dan folder hasil — biaya: senior butuh dua panggilan per asisten.
- Ruling: subagent tidak mengambil `assistant:<bidang>`/`assistant:total` dan tidak dihitung ke `limits` project; batas bidang 0 tetap mematikan; jumlah paralel hanya diatur teks persona senior — batas itu menjaga RAM session, subagent tidak membuat session, dan Studio tidak menerima sinyal selesai subagent untuk melepas slot — biaya: senior bisa menjalankan subagent melebihi batas (beban token dan konteks senior, bukan RAM).
- Ruling: `heavy`, `browser`, dan akun untuk subagent dipegang pane senior lewat hook Task 12 dan tool yang ada, tanpa kode baru — hook dan MCP subagent berjalan di proses senior dengan `HERDR_PANE_ID` senior — biaya: lease yang lupa dilepas subagent tertahan atas nama senior sampai umur 15 menit habis.
- Ruling: lapor → review → pensiun, `AUTO_RETIRE_MS`, deteksi pane mati, dan `reconcile` tidak berlaku untuk subagent; tidak ada `Member` — hasil kembali in-process sebagai jawaban `Agent` — biaya: subagent tidak terlihat di `teams.json` dan sidebar plan 3b, dan tidak bisa diajak bicara user.
- Ruling: mode subagent menolak `branch` dan `cwd` — tanpa space herdr Studio tidak bisa memberi worktree, dan subagent memakai folder kerja senior — biaya: subagent paralel berbagi satu checkout; tugas yang butuh branch harus mode pane.
- Ruling: file agent yang sudah dipasang dipakai sebagai definisi subagent (frontmatter `name`/`description`/`model`, tanpa `tools` supaya tool MCP Studio terwarisi); description asisten diberi awalan `Asisten Studio: hanya dipanggil senior Studio, bukan untuk delegasi otomatis. ` dan teks asisten/senior mendapat bagian mode subagent — frontmatter sudah valid; tanpa awalan, session biasa user bisa mendelegasikan otomatis ke asisten Studio — biaya: file asisten di setiap config dir ditulis ulang sekali saat Simpan berikutnya di Pengaturan → Tim.
- Ruling: `team_config()` mendapat `assistant_modes`, dan prompt subagent memuat `Aturan project` persona asisten — `team_config()` yang dipanggil subagent menjawab untuk senior — biaya: aturan project yang berubah selama subagent berjalan tidak terbaca.
- Ruling: `queue_task` berpersona (Task 13) mengabaikan mode dan selalu memakai pane — antrean tidak punya senior yang bisa memanggil `Agent` — biaya: tidak ada.

## Global Constraints

- Semua perintah cargo/pnpm/vitest lewat `herdr-shell-cli heavy --` dengan `CARGO_BUILD_JOBS=2`, test di-scope: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::`, `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/x.test.ts`. Jangan ubah profil build Cargo. Jangan jalankan dua build Rust bersamaan.
- Pesan commit bahasa Indonesia, diakhiri baris `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Teks UI, pesan error, dan teks pesan Studio bahasa Indonesia.
- Tidak ada data klien di repo ini (nama perusahaan, kunci tiket, nama orang). Contoh generik: tim `epic-toko`, akun `ADMIN1`.
- TDD; setiap task satu commit yang bisa direview sendiri.
- Amplop pesan persis: `[studio from=<pane> persona=<id> task=<id tugas|->] <isi>`. Pesan dari Studio sendiri: `from=studio persona=studio`.
- Identitas pemanggil tool tim = `LeaseHolder::from_origin(&ctx.origin)` (env pane). Argumen tidak pernah menentukan pengirim.
- Hanya senior yang membuat asisten, hanya untuk bidangnya; hanya orchestrator yang membuat senior; asisten tidak membuat pane. Pesan hanya dalam tim yang sama.
- Pensiun otomatis: laporan tidak di-review 30 menit (`AUTO_RETIRE_MS = 1_800_000`). Worktree dan branch tidak pernah dihapus Studio.
- Tetap event-driven: tidak ada loop polling baru.
- Tool tim tanpa GUI → `Err("Adinverse Studio belum berjalan; tim butuh aplikasi terbuka")`.

## Review Focus

1. **`send_message` ke agent yang sedang `working` atau menunggu izin (`blocked`)** → teks tidak masuk di tengah giliran atau ke dialog izin; tertahan lalu terkirim sekali, urut, saat penerima `idle`/`done`. (Task 8: `waits_for_idle_and_keeps_order`, `blocked_recipient_never_receives`)
2. **`spawn_assistant` yang masih menunggu slot lalu koneksi MCP putus (agent di-interrupt)** → tidak ada pane yang dibuat, tidak ada lease tertinggal. (Task 7: `caller_hangs_up_while_waiting`)
3. **Asisten mati setelah melapor, lalu 30 menit lewat** → ditandai gagal sekali, lease lepas, senior diberi tahu sekali (tidak ada pesan kedua dari pensiun otomatis). (Task 10: `dead_after_report_is_reported_once`)
4. **GUI restart dengan tim hidup** → tim dan anggota kembali dari `teams.json`; pewaktu 30 menit melanjutkan dari `reported_ms` tersimpan; slot asisten diambil ulang. (Task 10: `restart_restores_teams_and_timers`)
5. **Perintah majemuk di hook** (`cd web && FOO=1 pnpm exec vitest run x`) → ditolak dengan saran `adinverse-studio-cli heavy -- pnpm exec vitest run x`; yang sudah dibungkus lolos; stdin rusak lolos. (Task 12: `compound_commands`, `wrapped_is_allowed`, `bad_input_allows`)
6. **Bidang FE diset subagent saat slot `assistant:fe` penuh** → `spawn_assistant` langsung menjawab `mode:"subagent"` tanpa menunggu, tanpa pane, tanpa lease; asisten pane yang hidup tidak terganggu. (Task 14: `subagent_mode_ignores_full_slots`, `subagent_mode_returns_agent_call`)

---

### Task 1: Pindah pemegang lease dan lease asisten tanpa umur

**Files:**
- Modify: `src-tauri/src/gate/lease.rs`, `src-tauri/src/gate/lease_ops.rs`

**Interfaces:**
- Consumes: `LeaseBook`, `GateService` (plan 2 Task 7, 9).
- Produces:
  - `LeaseBook::reassign(&mut self, id: &str, from: &LeaseHolder, to: LeaseHolder, now_ms: u64) -> Result<LeaseInfo, String>` — error sama dengan `release` (`lease <id> tidak dikenal`, `lease <id> milik pane lain`); `acquired_ms = now`, `expires_ms = now + LEASE_TTL_MS`.
  - `LeaseBook::expire` melewati lease `Slot { gate }` dengan `gate.is_assistant()`.
  - `pub const PENDING_PREFIX: &str = "pending:";` — `LeaseBook::release_gone` melewati pemegang yang pane-nya berawalan `pending:` (pemegang sementara sebelum pane ada; dipakai antrean di Task 13).
  - `GateService::reassign_lease(self: &Arc<Self>, id: &str, from: &LeaseHolder, to: LeaseHolder) -> Result<LeaseInfo, String>` — juga menulis ulang file holder slot (session pemegang baru); kirim `EV_LEASES`.
  - `GateService::holder_leases(&self, holder: &LeaseHolder) -> Vec<LeaseInfo>`.

- [ ] **Step 1: Tulis test gagal**
  - `lease::reassign_moves_and_restarts_grace`: lease `assistant:fe` milik A → `reassign(s1, A, B, t)` → holder B, `acquired_ms == t`; `release_gone` untuk B dalam grace kosong; reassign oleh C → Err `milik pane lain`.
  - `lease::pending_holder_is_not_reaped`: lease milik `kerja/pending:queue-t1` → `release_gone("kerja", [], acquired + 60_000)` kosong.
  - `lease::assistant_slots_never_expire`: `assistant:fe` dan `browser` dibuat di t=0 → `expire(t + 10 * LEASE_TTL_MS)` hanya mengembalikan `browser`.
  - `lease_ops::reassign_updates_holder_file`: `lease_slot(assistant:fe, A)` → `reassign_lease` ke B → `slot_holders()` slot itu milik session B; `holder_leases(B)` berisi lease itu; `holder_leases(A)` kosong.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::lease`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: lease asisten bisa pindah pemegang dan tanpa umur`

### Task 2: Model tim dan `teams.json`

**Files:**
- Create: `src-tauri/src/team/mod.rs`, `src-tauri/src/team/model.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod team;`)

**Interfaces:**
- Consumes: `studio::personas::Role`.
- Produces (`team::model`):
  - `pub const TEAMS_FILE: &str = "teams.json"; pub const EV_TEAMS: &str = "teams-changed"; pub const EV_TEAM_MESSAGE: &str = "team-message"; pub const AUTO_RETIRE_MS: u64 = 30 * 60_000; pub const MAX_MESSAGE_CHARS: usize = 2000;`
  - `#[serde(rename_all = "lowercase")] pub enum TeamKind { Epic, Bugfix }`
  - `#[serde(rename_all = "camelCase")] pub enum TeamMode { #[default] Manual }` (plan 3c menambah `FullAuto`; varian tidak dikenal saat dibaca → `Manual`).
  - `#[serde(rename_all = "camelCase")] pub enum MemberState { Starting, Working, Review, Revision, Failed, Retired }` + `pub fn label(&self) -> &'static str` (`mulai`, `kerja`, `review`, `revisi`, `gagal`, `pensiun`).
  - `#[serde(rename_all = "camelCase")] pub struct Member { pub pane: String, pub workspace_id: String, pub persona: String, pub role: Role, pub field: Option<String>, pub parent: Option<String>, pub task_id: Option<String>, pub title: Option<String>, pub cwd: String, pub branch: Option<String>, pub state: MemberState, pub lease_ids: Vec<String>, pub created_ms: u64, pub reported_ms: Option<u64>, pub report_path: Option<String> }`
  - `#[serde(rename_all = "camelCase")] pub struct Team { pub name: String, pub kind: TeamKind, pub mode: TeamMode, pub session: String, pub workspace_id: String, pub cwd: String, pub repo: Option<String>, pub config_dir: Option<String>, pub results_dir: String, pub created_ms: u64, pub next_task: u32, pub closed: bool, pub members: Vec<Member> }`
  - `#[serde(rename_all = "camelCase", default)] pub struct TeamsFile { pub version: u32, pub teams: Vec<Team> }` dengan:
    - `live(&self) -> impl Iterator<Item = &Team>` (tidak `closed`), `live_count(&self) -> usize`.
    - `member(&self, session: &str, pane: &str) -> Option<(&Team, &Member)>` — hanya anggota tidak `Retired`, tim hidup.
    - `member_mut(&mut self, session, pane) -> Option<(&mut Team, usize)>`.
    - `live_assistants(&self, repo: Option<&str>, field: &str) -> usize` — status `Starting|Working|Review|Revision`.
  - `pub fn sanitize_key(key: &str) -> Result<String, String>` — huruf kecil, spasi/`_` → `-`, sisa `[a-z0-9-]`, 1–32 char; kosong → `Kunci epic wajib diisi`; karakter lain → `Kunci epic hanya huruf, angka, '-'`.
  - `pub fn team_name(kind: TeamKind, key: Option<&str>, taken: &[&str]) -> Result<String, String>` — `epic-<key>` (sudah dipakai di session → `Tim epic-<key> sudah ada`); `bugfix`, lalu `bugfix-2`, `bugfix-3`.
  - `pub fn task_id(field: &str, n: u32) -> String` — `fe-3`.
  - `pub fn envelope(from: &str, persona: &str, task: Option<&str>, body: &str) -> String`.
  - `#[derive(Debug, Clone, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct TeamMessageEvent { pub session: String, pub team: String, pub from: String, pub to: String, pub direction: String, pub task: Option<String>, pub at_ms: u64 }` — payload `EV_TEAM_MESSAGE` (dikirim Task 8).

- [ ] **Step 1: Tulis test gagal** di `model.rs`:
  - `names`: `team_name(Epic, Some("Toko Baru"), &[])` == `epic-toko-baru`; `Some("")` Err `Kunci epic wajib diisi`; `Some("a/b")` Err; `team_name(Bugfix, None, &["bugfix"])` == `bugfix-2`; epic yang sudah ada → Err `Tim epic-toko sudah ada`.
  - `envelope_format`: `envelope("w1:p2", "senior-fe", Some("fe-3"), "cek ini")` == `[studio from=w1:p2 persona=senior-fe task=fe-3] cek ini`; tanpa task → `task=-`.
  - `member_lookup_skips_retired_and_closed`: anggota `Retired` dan tim `closed` tidak ditemukan.
  - `live_assistants_counts_per_repo_and_field`: dua asisten fe repo A (satu `Review`), satu fe repo B, satu `Failed` → `live_assistants(Some(A), "fe") == 2`.
  - `unknown_mode_reads_as_manual`: JSON tim dengan `"mode":"fullAuto"` → `TeamMode::Manual`, sisa tim terbaca.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::model`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus.** Expected: 5 passed.
- [ ] **Step 5: Commit** `feat: model tim persona`

### Task 3: Peluncuran pane persona

**Files:**
- Modify: `src-tauri/src/queue/launch.rs`
- Create: `src-tauri/src/team/launch.rs`

**Interfaces:**
- Consumes: `HerdrApi`, `LaunchFailure`, `wait_ready`, `START_BUDGET`, `PROMPT_BUDGET` (yang ada); `studio::personas::agent_name`.
- Produces:
  - `queue::launch`: `pub async fn start_in_pane(api: &dyn HerdrApi, session: &str, pane: &str, name: &str, kind: &str, args: &[String], prompt: &str) -> Result<(), String>` — `agent.start {name, kind, pane_id, args}` (field `args` hanya bila tidak kosong), tunggu siap bila `launch_pending`, lalu `agent.prompt` dengan ulang `agent_not_ready` seperti sekarang. `launch` memanggilnya (perilaku dan test lama tidak berubah); `TaskSpec` mendapat `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub args: Vec<String>` yang diteruskan.
  - `team::launch`:
    - `pub fn persona_args(persona: &str, results_dir: &str) -> Vec<String>` — `["--agent", "studio-<persona>", "--add-dir", results_dir]`.
    - `pub async fn set_config_dir(api: &dyn HerdrApi, session: &str, pane: &str, dir: Option<&str>) -> Result<(), String>` — `None` → tidak ada panggilan; `Some(d)` → `pane.send_text {pane_id, text: "export CLAUDE_CONFIG_DIR=<quote_path(d)>"}` lalu `pane.send_keys {pane_id, keys: ["enter"]}`.
    - `pub async fn start_persona(api: &dyn HerdrApi, session: &str, pane: &str, persona: &str, agent_label: &str, results_dir: &str, config_dir: Option<&str>, prompt: &str) -> Result<(), String>` — `set_config_dir` lalu `start_in_pane(.., "claude", &persona_args(..), prompt)`.
    - `pub fn ensure_installed(config_dir: &Path, persona: &str) -> Result<(), String>` — `<dir>/agents/studio-<persona>.md` ada dan bertanda; selain itu `Persona <label> belum terpasang di <dir>; pilih dir itu di Pengaturan → Tim lalu Simpan`.

- [ ] **Step 1: Tulis test gagal** (pola `FakeApi`):
  - `queue::launch::launch_passes_args_only_when_set`: `TaskSpec` tanpa `args` → panggilan `agent.start` sama persis dengan test lama (tanpa kunci `args`); dengan `args ["--agent","studio-fe-assistant"]` → kunci `args` ikut.
  - `team::launch::persona_start_sequence`: `start_persona(.., Some("/home/u/.claude-kerja"), "halo")` → metode berurutan `pane.send_text`, `pane.send_keys`, `agent.start`, `agent.prompt`; `agent.start` berisi `kind:"claude"` dan `args:["--agent","studio-senior-fe","--add-dir","/data/teams/s/epic-toko"]`; tanpa config dir → tanpa `pane.send_*`.
  - `team::launch::ensure_installed_checks_mark`: file tanpa tanda atau tidak ada → Err berisi `belum terpasang`; file hasil `render_agent_file` → Ok.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib queue::launch team::launch`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib queue:: team::`
  Expected: PASS.
- [ ] **Step 5: Uji manual singkat** (session herdr uji, `~/.claude-uji` dari uji manual 3a-1): panggil `start_persona` lewat test `#[ignore]` atau `spikes/probe.py` → pane menjalankan `claude --agent studio-senior-fe --add-dir …` dengan `CLAUDE_CONFIG_DIR` yang benar (`pane.process_info` → `argv`); catat hasil di `docs/spikes/2026-11-28-p3a-persona-launch.md`. Bila `agent.start` menolak `args` atau `--agent`, berhenti dan laporkan.
- [ ] **Step 6: Commit** `feat: luncurkan pane dengan persona studio`

### Task 4: `TeamService`: buat dan tutup tim

**Files:**
- Create: `src-tauri/src/team/service.rs`
- Modify: `src-tauri/src/team/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/app/commands.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: Task 2, 3; `StudioSettings`, `load_layer`, `config_dir_for`, `repo_key` (3a-1); `GateService::release_holder` (plan 2); `HerdrApi`, `PaneSource`, `Emitter`, `MemoryNotifier`.
- Produces:
  - `pub struct TeamService { … }`; `pub fn new(data_dir: &Path, gate: Arc<GateService>, api: Arc<dyn HerdrApi>, panes: Arc<dyn PaneSource>, studio: Arc<StudioSettings>, emitter: Arc<dyn Emitter>, notifier: Arc<dyn MemoryNotifier>) -> Arc<Self>` (memuat `teams.json`); `with_clock(.., clock: Arc<dyn Fn() -> u64 + Send + Sync>)` untuk test.
  - `pub fn view(&self) -> TeamsFile` (tim hidup saja); setiap perubahan menulis `teams.json` (atomik, `datafile::update_json`) dan mengirim `EV_TEAMS` dengan `{teams}`.
  - `#[serde(rename_all = "camelCase")] pub struct NewTeam { pub kind: TeamKind, pub epic_key: Option<String>, pub seniors: Vec<String>, pub session: String, pub cwd: String }`
  - `pub async fn create_team(self: &Arc<Self>, req: NewTeam) -> Result<Team, String>` — pemeriksaan berurutan, error persis: fitur off → `Fitur tim belum aktif di Pengaturan`; orchestrator off → `Orchestrator dimatikan di Pengaturan`; senior bukan id senior → `Persona <id> bukan senior`; senior off → `<label> dimatikan di Pengaturan`; `live_count >= team_limit` → `Batas tim tercapai (<n>/<n>)`; nama (Task 2); persona belum terpasang di config dir project (`ensure_installed`, config dir = `config_dir_for(cwd)` atau `~/.claude`). Lalu: buat folder hasil `<data>/teams/<session>/<tim>/`; `workspace.create {cwd, label: <tim>, focus: true}`; pane awal = orchestrator; senior pertama `pane.split {target_pane_id: orchestrator, direction: "right"}`, berikutnya `direction: "down"` dari senior sebelumnya; simpan tim (anggota `Starting`) sebelum meluncur; `start_persona` paralel per pane dengan prompt awal `envelope("studio","studio",None, "Kamu <label> tim <tim> (<epic|bugfix>). Panggil team_config() lalu tunggu tugas.")` (orchestrator: `… lalu tunggu tugas dari user.`). Sukses → `Working`; gagal → `Failed` dan error dikumpulkan; tim tetap dibuat. Hasil: tim + `notifier.alert("Tim <tim> dibuat", "<n> pane gagal: …")` bila ada yang gagal.
  - `pub async fn close_team(self: &Arc<Self>, session: &str, name: &str) -> Result<(), String>` — untuk setiap anggota belum `Retired`: `gate.release_holder(&holder, true)`; `workspace.close` untuk space tim dan space setiap asisten (error per space diabaikan); semua anggota `Retired`, tim `closed`. Folder hasil tetap. Tim tidak dikenal → `Tim <name> tidak ditemukan`.
  - Command Tauri `teams_list() -> TeamsFile`, `team_create(req: NewTeam) -> Result<Team, String>`, `team_close(session, name) -> Result<(), String>`; TS `teamsList()`, `teamCreate(req)`, `teamClose(session, name)`, `onTeams(cb)`, tipe `Team`, `Member`, `NewTeam`.
  - `lib.rs`: `TeamService::new(..)` setelah `QueueService`, `app.manage`, dan disimpan untuk `AppControl` (Task 6).

- [ ] **Step 1: Tulis test gagal** (FakeApi, fake `PaneSource`, `StudioSettings` di tempdir dengan persona terpasang di config dir uji):
  - `creates_epic_with_layout`: `NewTeam {Epic, "toko", [senior-fe, senior-qa]}` → urutan metode `workspace.create`, `pane.split` (right), `pane.split` (down), lalu tiga `agent.start`; tim `epic-toko`, 3 anggota `Working`, `teams.json` berisi tim, `EV_TEAMS` terkirim.
  - `create_checks_in_order`: fitur off, orchestrator off, `senior-xx`, senior off, batas tim 1 dengan satu tim hidup → error persis di Interfaces; tidak ada panggilan herdr.
  - `not_installed_is_refused`: config dir tanpa file persona → Err berisi `belum terpasang`, tanpa panggilan herdr.
  - `failed_senior_keeps_team`: `agent.start` kedua gagal → tim dibuat, anggota itu `Failed`, `notifier` dipanggil sekali.
  - `close_releases_and_closes`: tim dengan satu asisten (anggota manual + lease `assistant:fe` di gate uji) → `close_team` → `workspace.close` untuk dua space, `holder_leases` asisten kosong, `view()` tanpa tim itu, folder hasil masih ada.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::service`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: buat dan tutup tim persona`

### Task 5: Dialog "Tim baru" dan tutup tim dari palet

**Files:**
- Create: `src/lib/team-new.ts`, `src/lib/team-new.test.ts`, `src/components/TeamNewDialog.svelte`
- Modify: `src/lib/palette.ts`, `src/lib/palette-actions.ts`, `src/lib/menus.ts`, `src/components/Sidebar.svelte`, `src/App.svelte`

**Interfaces:**
- Consumes: Task 4 TS API; `api.teamSettingsGet()` (3a-1); `ConfirmDialog.svelte`.
- Produces:
  - `team-new.ts`: `export type TeamNewForm = { kind: 'epic' | 'bugfix'; epicKey: string; seniors: string[] }`; `defaultSeniors(kind, v: TeamSettingsView): string[]` — `manualSeniors` → `[]`; epic → semua senior on; bugfix → `senior-fe`, `senior-qa`, `senior-be` yang on; `validateTeamNew(f): string | null` — epic tanpa kunci → `Kunci epic wajib diisi`; `teamNameHint(f): string` — `epic-<kunci>` atau `bugfix`; `estimateGb(f): string` — `(1 + seniors) * 0,5` → `≈ 2 GB` (koma desimal, satu angka di belakang koma bila perlu).
  - `TeamNewDialog` props `{ session: string; cwd: string; onClose: () => void }`: radio Epic/Bugfix, input kunci (hanya epic), centang senior (label dari katalog), teks `Nama tim: <hint> · RAM ≈ <n> GB`, tombol `Buat tim` / `Batal`; error dari `teamCreate` tampil di `role="alert"`. Fitur tim off → teks `Fitur tim belum aktif. Aktifkan di Pengaturan → Tim.` dan tombol `Buat tim` nonaktif.
  - Palet: aksi `newTeam` `Tim baru…` (session aktif, folder space terfokus) dan satu aksi `closeTeam:<session>/<nama>` `Tutup tim <nama>` per tim hidup di session aktif → `ConfirmDialog` `Tutup tim <nama>? Semua pane tim ditutup, folder hasil tetap.` → `teamClose`.
  - `menus.ts` `groupMenu`: item `{ id: 'newTeam', label: 'Tim baru…' }` setelah `Worktree baru…`; `Sidebar.svelte` menanganinya dengan folder grup.

- [ ] **Step 1: Tulis test gagal** (vitest): `defaultSeniors` untuk epic/bugfix/manual dengan `senior-designer` off; `validateTeamNew`; `teamNameHint({kind:'epic', epicKey:'Toko Baru'})` == `epic-toko-baru` (aturan sama dengan `sanitize_key`); `estimateGb` 3 senior → `≈ 2 GB`, 5 senior → `≈ 3 GB`; `menus.test.ts` `groupMenu` memuat `newTeam` untuk grup repo dan tidak untuk grup tanpa kunci; `palette.test.ts` memuat `Tim baru…`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/team-new.test.ts src/lib/menus.test.ts src/lib/palette.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: dialog tim baru dan tutup tim`

### Task 6: Identitas pemanggil, kontrol tim, dan `spawn_senior`

**Files:**
- Create: `src-tauri/src/team/ops.rs`, `src-tauri/src/mcp/team_tools.rs`
- Modify: `src-tauri/src/control/proto.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/mcp/tools.rs`, `src-tauri/src/mcp/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/team/service.rs`

**Interfaces:**
- Consumes: Task 4; `CallerInfo`, `AppControl.caller_lookup` (3a-1); `LeaseHolder`.
- Produces:
  - `#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")] pub enum TeamOp { SpawnSenior { persona: String } }` (task berikut menambah varian).
  - `Request::Team { holder: LeaseHolder, op: TeamOp }` → nol atau lebih `Waiting`, lalu `Json(Value)` atau `Error { message }`. Tanpa `TeamService` → `Error { "tim belum berjalan" }`.
  - `AppControl` mendapat `pub teams: Option<Arc<TeamService>>`; `caller_lookup` diisi `TeamService::caller`.
  - `TeamService::caller(&self, h: &LeaseHolder) -> Option<CallerInfo>` (persona, tim, kind, folder hasil — asisten: folder tugasnya —, `task_id`, `senior_pane` = parent, `orchestrator_pane`).
  - `TeamService::handle(self: &Arc<Self>, holder: LeaseHolder, op: TeamOp, out: &ReplySink) -> Result<Value, String>` — pemanggil bukan anggota tim hidup → `Err("pane ini bukan anggota tim Studio")`.
  - `spawn_senior(persona)`: pemanggil bukan orchestrator → `Hanya orchestrator yang boleh membuat senior`; bukan id senior → `Persona <id> bukan senior`; off → `<label> dimatikan di Pengaturan`; sudah ada di tim (belum `Retired`/`Failed`) → `<label> sudah ada di tim ini`. Pane baru = `pane.split {target_pane_id: <senior terakhir atau orchestrator>, direction: <down|right>}` di space tim; luncur seperti Task 4. Hasil `{pane, persona}`.
  - `mcp::team_tools`: `pub async fn team_call(ctx: &McpCtx, op: TeamOp) -> Result<Value, String>` (holder dari origin; tanpa GUI → pesan Global Constraints; baca `Waiting` sampai balasan akhir, `next_reply_timeout` 60 dtk), tool `spawn_senior { persona }` — deskripsi `Orchestrator: tambahkan senior ke tim ini (mis. senior-designer).`

- [ ] **Step 1: Tulis test gagal**
  - `proto::every_variant_roundtrips` + `Request::Team` dengan `SpawnSenior`; wire `{"cmd":"team","holder":{"session":"s","pane":"p"},"op":{"op":"spawnSenior","persona":"senior-be"}}`.
  - `team::ops::spawn_senior_rules`: dipanggil senior → Err `Hanya orchestrator…`; bukan anggota → Err `bukan anggota tim`; `senior-fe` yang sudah ada → Err `sudah ada`; `senior-be` → `pane.split` dengan target senior terakhir lalu `agent.start` berisi `studio-senior-be`; anggota baru `Working`.
  - `team::service::caller_info`: orchestrator → `persona "orchestrator"`, `task_id None`; asisten (anggota manual) → `senior_pane` = parent, `results_dir` berakhir `tasks/fe-1`.
  - `mcp::team_tools::needs_gui_and_pane`: control `nope` → Err `belum berjalan`; origin tanpa pane → Err berisi `pane herdr`.
  - `tools::tool_names_sorted` dan `mcp::stdio_initialize_and_list_tools` memuat `spawn_senior`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team:: control:: mcp::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: kontrol tim dan spawn_senior`

### Task 7: `spawn_assistant`

**Files:**
- Modify: `src-tauri/src/team/ops.rs`, `src-tauri/src/team/service.rs`, `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`

**Interfaces:**
- Consumes: Task 1 (`reassign_lease`), Task 3, Task 6; `GateService::lease_slot`, `release_lease`, `release_holder`; `GateName::assistant`; `TeamSettings::persona_on`, `ProjectLayer.front.limits`.
- Produces:
  - `TeamOp::SpawnAssistant { field: Option<String>, kind: Option<String>, title: Option<String>, task: String, cwd: Option<String>, branch: Option<String>, timeout_s: u64 }`.
  - Pemeriksaan (error persis): pemanggil bukan senior → `Hanya senior yang boleh membuat asisten`; `field` (bawaan bidang senior) beda dari bidang senior → `<label senior> hanya boleh membuat asisten <bidang>`; bidang tanpa asisten (designer) → `Bidang designer tidak punya asisten`; Product: `kind` `riset` → `product-research`, `penulis` → `product-writer`, kosong/lain → `Asisten product: isi kind riset atau penulis`; persona asisten off atau batas bidang 0 → `<label> dimatikan di Pengaturan`; `task` kosong → `Tugas wajib diisi`; `task` > 4000 char → `Tugas terlalu panjang; tulis ke file dan kirim path-nya`; `branch` tidak lolos `valid_branch` → `Nama branch tidak valid`.
  - Batas project: `live_assistants(repo, field) >= limits project` → `Ok({spawned:false, reason:"batas project <bidang> tercapai (<n>/<n>)"})`.
  - Urutan: id tugas `task_id(field, team.next_task += 1)`; `lease_slot(assistant:<f>, holder = senior, timeout = min(timeout_s, 600))` lalu `lease_slot(assistant:total, ..)`; habis waktu/ditolak → lepas yang sudah dipegang, `Ok({spawned:false, reason})`; koneksi putus → lepas, tidak membuat apa pun. Lalu folder `tasks/<id>/`; `worktree.create {branch, cwd, focus:false}` atau `workspace.create {cwd, label:"<tim> · <id>", focus:false}`; anggota `Starting` disimpan (parent = pane senior, `title` = `title` atau 60 char pertama tugas); `reassign_lease` kedua lease ke pane baru (`lease_ids` dicatat); `start_persona` dengan prompt `envelope(<senior pane>, <senior id>, Some(id), "<task>\n\nFolder hasil: <dir>\nSelesai: tulis laporan di folder hasil lalu panggil report_task.")` → `Working`.
  - Gagal setelah space dibuat: `release_holder(pane, true)`, `workspace.close` space itu, anggota `Failed`, `Err("gagal membuat asisten: <pesan>")`.
  - Hasil sukses `{spawned:true, pane, task_id, workspace_id, results_dir}`.
  - Tool `spawn_assistant { task (wajib), field?, kind?, title?, cwd?, branch?, timeout_s? (bawaan 300, maks 600) }` — deskripsi menyebut: hanya untuk bidang senior pemanggil, menunggu slot `assistant:<bidang>`, `{spawned:false, reason}` bila waktu habis.

- [ ] **Step 1: Tulis test gagal** (`#[tokio::test(start_paused = true)]`, `GateService` nyata di tempdir, `gate_slots {assistant:fe: 1, assistant:total: 2}`):
  - `spawns_with_slots_held_by_new_pane`: senior-fe → `spawned:true, task_id:"fe-1"`; `holder_leases(pane baru)` berisi `assistant:fe` dan `assistant:total`; `holder_leases(senior)` kosong; prompt `agent.prompt` diawali `[studio from=<senior> persona=senior-fe task=fe-1] `; `agent.start` args `studio-fe-assistant`.
  - `waits_for_field_slot_then_times_out`: satu asisten fe hidup → panggilan kedua `timeout_s 5` → `Waiting` lalu `{spawned:false, reason}` berawalan `slot assistant:fe penuh (1/1)`; tidak ada lease `assistant:total` tertinggal.
  - `caller_hangs_up_while_waiting`: tutup sink saat menunggu → tidak ada `workspace.create`, `list_leases()` hanya milik asisten pertama.
  - `role_and_field_rules`: orchestrator, asisten, senior-qa minta `fe`, senior-designer, product tanpa kind → error persis.
  - `project_limit_refuses`: `STUDIO.md` `limits: {fe: 1}` dengan satu asisten fe hidup di repo itu → `{spawned:false, reason:"batas project fe tercapai (1/1)"}` tanpa menunggu gate.
  - `launch_failure_cleans_up`: `agent.start` gagal → anggota `Failed`, `workspace.close` space itu, tidak ada lease tersisa.
  - `branch_uses_worktree`: `branch "fe-1-perbaikan"` → `worktree.create` dengan branch itu.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::ops`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team:: mcp::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: spawn_assistant dengan slot asisten`

### Task 8: `send_message` dan kotak keluar

**Files:**
- Create: `src-tauri/src/team/messages.rs`
- Modify: `src-tauri/src/team/ops.rs`, `src-tauri/src/team/service.rs`, `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`

**Interfaces:**
- Consumes: Task 2 (`envelope`, `MAX_MESSAGE_CHARS`), Task 6; `PaneSource::panes`/`changes`; `HerdrApi` `agent.prompt`.
- Produces:
  - `TeamOp::SendMessage { to: String, text: String, task: Option<String> }`.
  - `messages.rs` (murni): `pub fn resolve_target(team: &Team, from_pane: &str, to: &str) -> Result<String, String>` — `to` = id pane anggota hidup tim itu, atau id persona dengan tepat satu anggota hidup; error: `Penerima <to> tidak ada di tim ini`, `Ada <n> <persona> di tim ini; pakai id pane`, `Tidak bisa mengirim pesan ke diri sendiri`. `pub fn check_body(text: &str) -> Result<(), String>` — kosong → `Pesan kosong`; > 2000 char → `Pesan terlalu panjang (<n> karakter, maks 2000); tulis ke file dan kirim path-nya`; memuat `[studio ` → `Isi pesan tidak boleh memuat amplop [studio …]`. `pub fn direction(team: &Team, from: &Member, to: &Member) -> &'static str` — `tugas` (orchestrator→senior, senior→asistennya), `laporan` (kebalikannya), `pesan` (lainnya).
  - `pub struct Outbox` (di `TeamService`, `Mutex<BTreeMap<(String, String), VecDeque<String>>>` per `(session, pane)`), `TeamService::deliver_ready(self: &Arc<Self>)` — untuk setiap penerima dengan antrean: status pane `Idle` atau `Done` → kirim kepala lewat `agent.prompt {target, text}`, hapus setelah sukses, lanjut berikutnya hanya setelah status berikutnya terbaca bukan `Working` (satu pesan per perubahan status). `Working`/`Blocked`/`Unknown` → tunggu. Penerima hilang/`Retired` → antrean dibuang, pengirim diberi pesan Studio `Pesan ke <pane> tidak terkirim: penerima sudah tidak ada`.
  - `send_message`: amplop `envelope(from_pane, from_persona, task.or(sender.task_id), text)`; antrean kosong dan penerima `Idle`/`Done` → kirim langsung, `{delivered:true}`; selain itu masuk antrean, `{queued:true, position}`. Kirim event `EV_TEAM_MESSAGE` dengan payload `TeamMessageEvent` (Task 2; `task` = id tugas di amplop atau `None`) saat benar-benar terkirim.
  - Senior → asisten miliknya berstatus `Review` → asisten `Revision`, `reported_ms = None`.
  - `TeamService::send_studio(self: &Arc<Self>, session: &str, to_pane: &str, task: Option<&str>, text: &str)` — pesan dari Studio (`from=studio persona=studio`) lewat kotak keluar yang sama (dipakai Task 9, 10).
  - `deliver_ready` dipanggil dari loop `spawn_watch` (Task 10) pada setiap `PaneSource::changes`.
  - Tool `send_message { to, text, task? }` — deskripsi menyebut amplop, batas 2000 karakter, dan bahwa pesan ditunda sampai penerima idle.

- [ ] **Step 1: Tulis test gagal**
  - `messages::resolve_and_check`: id pane, id persona unik, persona ganda, penerima tim lain, diri sendiri, kosong, 2001 char, isi memuat `[studio ` → hasil/error persis.
  - `team::ops::delivers_now_when_idle`: penerima `Idle` → satu `agent.prompt` dengan teks `[studio from=<orch> persona=orchestrator task=-] mulai`; event `team-message` `direction:"tugas"`.
  - `team::ops::waits_for_idle_and_keeps_order`: penerima `Working`, dua pesan → `{queued:true, position:1}`, `{queued:true, position:2}`, belum ada `agent.prompt`; status → `Idle` + `deliver_ready` → pesan pertama terkirim; status → `Working` lalu `Done` → pesan kedua.
  - `team::ops::blocked_recipient_never_receives`: penerima `Blocked` dengan beberapa perubahan → tidak ada `agent.prompt` sampai `Idle`.
  - `team::ops::rejection_moves_review_to_revision`: asisten `Review` + `reported_ms` → senior mengirim catatan → `Revision`, `reported_ms None`.
  - `team::ops::gone_recipient_drops_queue_and_tells_sender`: penerima hilang dari view → antrean kosong, pengirim mendapat pesan Studio berisi `tidak terkirim`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama, lalu `--lib mcp::`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: send_message beramplop dengan kotak keluar`

### Task 9: `report_task` dan `retire_assistant`

**Files:**
- Create: `src-tauri/src/team/lifecycle.rs`
- Modify: `src-tauri/src/team/ops.rs`, `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`

**Interfaces:**
- Consumes: Task 8 (`send_studio`, kotak keluar), `GateService::release_holder`.
- Produces:
  - `TeamOp::ReportTask { status: String, summary: String, report_path: String }`, `TeamOp::RetireAssistant { pane: String }`.
  - `report_task`: pemanggil bukan asisten → `Hanya asisten yang melapor dengan report_task`; status bukan `selesai|gagal|butuh_keputusan` → `Status harus selesai, gagal, atau butuh_keputusan`; `summary` > 15 baris atau > 1500 char → `Ringkasan maks 15 baris; detail ke file laporan`; `report_path` tidak ada → `File laporan tidak ditemukan: <p>` (relatif = terhadap folder tugas). Lalu `release_holder(asisten, false)` (slot `assistant:*` tetap), status `Review`, `reported_ms = now`, `report_path` disimpan, pesan ke senior lewat kotak keluar: `[studio from=<asisten> persona=<id> task=<id tugas>] laporan <status>: <summary> (detail: <path>)` (arah `laporan`). Hasil `{reported:true, released:<n>}`. Lapor ulang dari `Revision` diperbolehkan.
  - `retire_assistant`: pemanggil bukan senior pemilik → `Hanya senior pemilik yang boleh memensiunkan asisten ini`; pane tidak dikenal → `Asisten <pane> tidak ditemukan`. `pub(crate) async fn retire(self: &Arc<Self>, session: &str, pane: &str, why: RetireWhy)` (`RetireWhy::{Accepted, Auto, Closed}`): `release_holder(pane, true)`, `workspace.close` space asisten, status `Retired`, `EV_TEAMS`. Worktree tidak dihapus. Hasil `{retired:true}`.
  - Tool `report_task { status, summary, report_path }` dan `retire_assistant { pane }` dengan deskripsi yang menyebut pelepasan slot/akun.

- [ ] **Step 1: Tulis test gagal**
  - `report_releases_browser_and_accounts_keeps_assistant_slot`: asisten memegang `assistant:fe`, `browser`, akun → `report_task` → `released: 2`, `holder_leases` hanya `assistant:fe`; status `Review`; senior menerima teks diawali `[studio from=<asisten> persona=fe-assistant task=fe-1] laporan selesai:`.
  - `report_validation`: dari senior, status `ok`, 16 baris, file tidak ada → error persis.
  - `retire_only_by_owner`: senior lain dan orchestrator → Err; pemilik → `workspace.close` space asisten, lease kosong, status `Retired`, `branch` asisten tetap tercatat dan tidak ada panggilan `worktree.remove`.
  - `report_again_after_revision`: `Revision` → `report_task` → `Review` dengan `reported_ms` baru.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::lifecycle team::ops`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team:: mcp::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: lapor dan pensiun asisten`

### Task 10: Pengaman: pensiun otomatis, pane mati, pulih setelah restart

**Files:**
- Modify: `src-tauri/src/team/lifecycle.rs`, `src-tauri/src/team/service.rs`, `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: Task 8, 9; `watch::Receiver<Sample>`, `PaneSource::changes`.
- Produces:
  - `pub const PANE_GONE_GRACE_MS: u64 = 30_000;` (sama dengan plan 2).
  - `TeamService::tick(self: &Arc<Self>)` — (a) asisten `Review` dengan `now - reported_ms >= AUTO_RETIRE_MS` → `retire(.., Auto)`, pesan Studio ke senior `Asisten <id tugas> dipensiunkan otomatis: laporan tidak di-review 30 menit. Laporan: <path>`, `notifier.alert("Asisten dipensiunkan otomatis", "<tim> · <id tugas>")`; (b) untuk setiap session terattach (`panes(session)` `Some`), anggota hidup yang pane-nya tidak ada dan `now - created_ms >= PANE_GONE_GRACE_MS` → `Failed`, `release_holder(pane, true)`; asisten → pesan Studio ke senior `Asisten <id tugas> berhenti sendiri; ditandai gagal.`; senior/orchestrator → `notifier.alert("Pane tim berhenti", "<tim> · <label>")` dan pesan Studio ke orchestrator bila masih hidup. Anggota `Failed` tidak diproses lagi (pensiun otomatis tidak berlaku).
  - `TeamService::spawn_watch(self: &Arc<Self>, sample: watch::Receiver<Sample>) -> JoinHandle<()>` — `select!` atas `sample.changed()` dan `panes.changes().changed()` → `deliver_ready()` lalu `tick()`.
  - `TeamService::reconcile(self: &Arc<Self>)` — dipanggil sekali setelah `new` di `lib.rs`: untuk setiap asisten hidup, `lease_slot(assistant:<f>)` dan `assistant:total` dengan pemegang pane asisten, batas waktu 1 dtk, `ReplySink::detached`; gagal → biarkan (catat ke stderr). `lease_ids` diperbarui.
  - `lib.rs`: `teams.reconcile()` lalu `teams.spawn_watch(rx.clone())`.

- [ ] **Step 1: Tulis test gagal** (`start_paused`, jam uji):
  - `auto_retire_after_30_minutes`: laporan di t=0 → `tick` di 29:59 tidak ada apa-apa; di 30:00 → `Retired`, senior menerima pesan berisi `dipensiunkan otomatis`, `notifier` sekali.
  - `revision_stops_timer`: `Review` lalu `Revision` → `tick` di 31 menit tidak memensiunkan.
  - `dead_after_report_is_reported_once`: asisten `Review`, pane hilang di t=1 menit → `Failed` + satu pesan ke senior; `tick` di 31 menit → tidak ada pesan/notifikasi tambahan.
  - `new_pane_survives_grace`: anggota baru, pane belum di view, `tick` di 10 dtk → tetap `Working`.
  - `unattached_session_untouched`: `panes("lain") = None` → anggota session itu tidak berubah.
  - `restart_restores_teams_and_timers`: `teams.json` dengan asisten `Review` (`reported_ms` 20 menit lalu) → `TeamService::new` + `reconcile` → lease `assistant:fe` dipegang pane asisten; `tick` 10 menit kemudian → `Retired`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::lifecycle`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: pensiun otomatis dan deteksi pane tim mati`

### Task 11: Triage FE/BE di tim bugfix (`record_triage`)

**Files:**
- Create: `src-tauri/src/team/triage.rs`
- Modify: `src-tauri/src/team/ops.rs`, `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`

**Interfaces:**
- Consumes: Task 6; `ProjectLayer.front.backend` (3a-1).
- Produces:
  - `TeamOp::RecordTriage { item: String, domain: String, evidence: String }`.
  - `triage.rs` (murni): `#[serde(rename_all = "lowercase")] pub enum Domain { Fe, Be, Both }` (`fe`, `be`, `keduanya`); `pub fn slug(item: &str) -> Result<String, String>` (aturan `sanitize_key`, error `Butir triage wajib diisi`); `pub fn triage_markdown(item: &str, domain: Domain, evidence: &str, backend: Backend, at: &str) -> String` — judul `# Triage <item>`, baris `Ranah: FE|BE|FE dan BE`, `Waktu: <at>`, bagian `## Bukti` berisi `evidence`, dan bila ranah memuat BE dan `backend: external`: bagian `## Tindak lanjut BE` berisi `BE dikerjakan tim lain: Senior BE membuat packet evidence, bukan perbaikan.`
  - `record_triage`: pemanggil bukan orchestrator → `Hanya orchestrator yang mencatat triage`; tim bukan bugfix → `Triage hanya untuk tim bugfix`; domain tidak dikenal → `Ranah harus fe, be, atau keduanya`; `evidence` kosong → `Bukti wajib diisi`, > 4000 char → `Bukti terlalu panjang; tulis ke file dan kirim path-nya`. Tulis `<folder hasil tim>/triage/<slug>.md` (menimpa versi lama). Hasil `{path, domain, be_action: "evidence_packet" | "fix" | null}`.
  - Tool `record_triage { item, domain, evidence }` — deskripsi: `Tim bugfix: catat hasil triage (ranah FE/BE/keduanya + bukti singkat) sebelum membagi tugas.`

- [ ] **Step 1: Tulis test gagal**
  - `triage::markdown_external_backend`: `Both` + `External` → memuat `Ranah: FE dan BE` dan `packet evidence`; `Fe` + `External` → tanpa bagian tindak lanjut.
  - `team::ops::record_triage_rules`: senior → Err; tim epic → Err `Triage hanya untuk tim bugfix`; `domain "x"` → Err; sukses → file ada di `<results>/triage/form-login.md` untuk item `Form login`, `be_action "evidence_packet"` untuk `be` + backend external, `"fix"` untuk backend own, `null` untuk `fe`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::triage team::ops`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama, lalu `--lib mcp::`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: catat triage tim bugfix`

### Task 12: Aturan hook `PreToolUse` (gate heavy dan browser)

**Files:**
- Create: `src-tauri/src/cli/hook_rules.rs`
- Modify: `src-tauri/src/cli/hook.rs`, `src-tauri/src/cli/mod.rs`

**Interfaces:**
- Consumes: stub `run_pre_tool_use` (3a-1 Task 6); `load_layer`, `TeamSettings::load` (3a-1); `Request::LeaseList`, `LeaseInfo` (plan 2); `holder_from_env` (plan 2 Task 11).
- Produces:
  - `hook_rules.rs` (murni):
    - `pub fn segments(cmd: &str) -> Vec<Vec<String>>` — pecah di `&&`, `||`, `;`, `|`, `&`, baris baru (di luar kutip), lalu `shell_words::split`; buang awalan `VAR=nilai`, `env`, `sudo`, `time`, `nice`, `command`; segmen tidak bisa di-split → kata dipisah spasi.
    - `pub fn wrapped_gate(seg: &[String]) -> Option<String>` — kata pertama ber-basename `adinverse-studio-cli`/`herdr-shell-cli` (atau `.exe`) diikuti `heavy` → gate dari `--gate <g>`/`--gate=<g>`, bawaan `heavy`.
    - `pub fn matches(seg: &[String], pattern: &str) -> bool` — kata pola (split spasi) adalah awalan kata segmen; kata pertama dibandingkan per basename.
    - `pub const BUILTIN_BROWSER: &[&str] = &["playwright", "playwright-cli", "chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "firefox", "npx playwright", "bunx playwright", "pnpm exec playwright", "pnpm dlx playwright"];`
    - `#[derive(Debug, PartialEq)] pub enum Verdict { Allow, Deny(String) }`
    - `pub struct HookInput { pub command: String, pub holds_browser_lease: Option<bool> }` (`None` = GUI tidak berjalan).
    - `pub trait HookRule { fn check(&self, seg: &[String], input: &HookInput) -> Option<Verdict>; }` dan `pub fn evaluate(rules: &[&dyn HookRule], input: &HookInput) -> Verdict` — segmen pertama yang ditolak menang (plan 3c menambah aturan tindakan keluar ke daftar ini).
    - `pub struct HeavyRule { pub patterns: Vec<String> }` — segmen cocok dan tidak dibungkus → `Deny("Perintah berat wajib lewat gate. Jalankan: adinverse-studio-cli heavy -- <segmen asli>")`.
    - `pub struct BrowserRule { pub patterns: Vec<String> }` (bawaan + project) — cocok, tidak dibungkus `--gate browser`, dan `holds_browser_lease != Some(true)` → `Deny` dengan teks: tanpa GUI `Browser butuh slot browser, dan Adinverse Studio belum berjalan. Buka aplikasinya, lalu jalankan: adinverse-studio-cli heavy --gate browser -- <segmen>`; dengan GUI `Browser wajib lewat gate browser: panggil acquire_slot {gate:"browser"} dulu (lepas dengan release_slot), atau jalankan: adinverse-studio-cli heavy --gate browser -- <segmen>`.
  - `hook.rs`: `pub async fn run_pre_tool_use(stdin: &str, env: &HashMap<String, String>, data_dir: &Path, control: &str) -> (String, i32)` — urutan: parse JSON (gagal → izinkan); `tool_name != "Bash"` → izinkan; tanpa `HERDR_PANE_ID` → izinkan; `cwd` dari input (bawaan env `PWD`); `load_layer(cwd, &TeamSettings::load(data_dir, None))` `None` → izinkan; lease hanya ditanyakan (`LeaseList`, batas 2 dtk) bila ada segmen cocok pola browser. Tolak → stdout `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":<teks>}}`, exit 0. Izinkan → stdout kosong, exit 0. Tidak pernah exit 2.

- [ ] **Step 1: Tulis test gagal**
  - `hook_rules::compound_commands`: pola `pnpm exec vitest`; `cd web && FOO=1 pnpm exec vitest run x` → `Deny` berisi `adinverse-studio-cli heavy -- pnpm exec vitest run x`; `echo "pnpm exec vitest"` → Allow; `ls | grep x; cargo test` dengan pola `cargo test` → Deny.
  - `hook_rules::wrapped_is_allowed`: `adinverse-studio-cli heavy -- pnpm exec vitest run`, `/usr/bin/herdr-shell-cli heavy --expect 2000 -- cargo test` → Allow; `adinverse-studio-cli heavy -- npx playwright test` tanpa lease → Deny (gate heavy bukan browser); dengan `--gate browser` → Allow.
  - `hook_rules::browser_lease`: `playwright-cli open http://localhost:3000` dengan `holds_browser_lease Some(true)` → Allow; `Some(false)` → Deny berisi `acquire_slot`; `None` → Deny berisi `belum berjalan`; `/opt/bin/chromium --headless` → dikenali.
  - `hook::bad_input_allows`: stdin `{bad`, tool `Edit`, tanpa `HERDR_PANE_ID`, cwd tanpa `STUDIO.md` → semuanya `("", 0)`.
  - `hook::deny_json_shape`: repo uji dengan `STUDIO.md` `heavy_commands: ["cargo test"]`, env pane → stdout JSON dengan `permissionDecision: "deny"`, exit 0.
  - `hook::lease_checked_through_gui`: server kontrol uji dengan `GateService` dan lease `browser` milik pane env → `playwright-cli open x` → `("", 0)`; lease milik pane lain → deny.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib cli::hook`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib cli::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: hook menolak perintah berat dan browser tanpa gate`

### Task 13: `queue_task` dengan persona

**Files:**
- Modify: `src-tauri/src/queue/model.rs`, `src-tauri/src/queue/scheduler.rs`, `src-tauri/src/mcp/tools.rs`, `src-tauri/src/cli/args.rs`

**Interfaces:**
- Consumes: Task 1, Task 3 (`TaskSpec.args`, `persona_args`); `GateService::lease_slot`, `reassign_lease`, `release_holder`.
- Produces:
  - `TaskSpec` mendapat `#[serde(default, skip_serializing_if = "Option::is_none")] pub persona: Option<String>`; `validate_spec`: persona bukan asisten → `Persona antrean harus asisten (mis. fe-assistant)`; `agent` selain `claude` → `Persona hanya untuk agent claude`.
  - Scheduler: task berpersona, sebelum peluncuran, mengambil `assistant:<bidang>` lalu `assistant:total` (pemegang = `LeaseHolder { session, pane: "pending:queue-<id>" }`, tidak dilepas oleh deteksi pane hilang, `ReplySink::detached`; `lease_slot` dibatasi 600 dtk (`MAX_LEASE_WAIT_S`), jadi habis waktu → ulangi panggilan sampai dapat atau task dibatalkan; batal saat menunggu → lepas yang sudah dipegang); peluncuran memakai `args = ["--agent", "studio-<persona>"]`; begitu space dibuat (`on_created`) → `reassign_lease` ke pane task; peluncuran gagal sebelum space ada → `release_holder(pending, true)`; task selesai/gagal/batal → `release_holder(pane task, true)`. Tanpa persona → perilaku sekarang, tidak menyentuh gate asisten.
  - MCP `queue_task` mendapat `persona?: string` (deskripsi: `Persona asisten Studio (mis. fe-assistant); menghitung ke batas asisten bidangnya.`); CLI `queue add --persona <id>`.

- [ ] **Step 1: Tulis test gagal**
  - `queue::model::spec_validation` ditambah: persona `senior-fe` → Err; `fe-assistant` + agent `codex` → Err; `fe-assistant` + claude → Ok.
  - `queue::scheduler::persona_task_holds_assistant_slot`: `gate_slots {assistant:fe: 1}`, dua task `fe-assistant` → hanya satu `agent.start` (dengan args `studio-fe-assistant`); task pertama selesai (status `working` lalu `idle`) → slot lepas, task kedua meluncur.
  - `queue::scheduler::plain_task_ignores_assistant_gates`: task tanpa persona dengan `assistant:fe` penuh → tetap meluncur.
  - `args::queue_add_persona`: `queue add --title a --prompt b --persona fe-assistant` ter-parse.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib queue:: cli::args`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib queue:: cli:: mcp::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: queue_task kenal persona asisten`

### Task 14: Asisten sebagai subagent

**Files:**
- Create: `src-tauri/src/studio/prompts/_assistant_subagent.md`, `src-tauri/src/studio/prompts/_senior_modes.md`
- Modify: `src-tauri/src/studio/settings.rs`, `src-tauri/src/studio/personas.rs`, `src-tauri/src/studio/team_config.rs`, `src-tauri/src/team/ops.rs`, `src-tauri/src/mcp/team_tools.rs`, `src/lib/api.ts`, `src/lib/team-settings.ts`, `src/lib/team-settings.test.ts`, `src/components/TeamSettingsForm.svelte`

**Interfaces:**
- Consumes: Task 3 (`ensure_installed`), Task 6 (`TeamService::caller`), Task 7 (`TeamOp::SpawnAssistant` dan pemeriksaannya), Task 2 (`envelope`, `task_id`, `Team.next_task`); 3a-1 `TeamSettings`, `settings::load`/`save`, `render_agent_file`, `apply_agents`, `ProjectLayer::rules_for`.
- Produces:
  - `settings.rs`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum AssistantMode { #[default] Pane, Subagent }` dengan `pub fn as_str(self) -> &'static str` (`pane`, `subagent`). `TeamSettings` mendapat `pub assistant_modes: BTreeMap<String, AssistantMode>` (JSON `assistantModes`, peta jarang: hanya bidang `subagent` ditulis UI, bawaan kosong). `pub fn assistant_mode(&self, field: &str) -> AssistantMode` — tidak ada di peta, `designer`, atau bidang tak dikenal → `Pane`. `validate`: kunci di luar `ASSISTANT_FIELDS` → `Bidang <f> tidak dikenal` (pesan sama dengan batas). Nilai tak dikenal di file (`"robot"`) → gagal parse → `load` memakai `default_for` (perilaku yang ada).
  - `personas.rs`: `pub const SUBAGENT_DESC_PREFIX: &str = "Asisten Studio: hanya dipanggil senior Studio, bukan untuk delegasi otomatis. ";`, `pub const ASSISTANT_SUBAGENT: &str = include_str!("prompts/_assistant_subagent.md");`, `pub const SENIOR_MODES: &str = include_str!("prompts/_senior_modes.md");`. `render_agent_file` tetap bertanda tangan sama; frontmatter tetap hanya `name`, `description`, `model` (tanpa `tools`, supaya tool MCP Studio terwarisi saat jadi subagent; tanpa `disallowedTools`, karena file yang sama dipakai `claude --agent`). Asisten: `description` = `SUBAGENT_DESC_PREFIX` + description, dan `ASSISTANT_SUBAGENT` disisipkan di antara body dan `COMMON`. Senior yang bidangnya punya asisten (`!assistants_of_field(f).is_empty()`): `SENIOR_MODES` disisipkan di antara body dan `COMMON`. Orchestrator dan designer tidak berubah.
  - `_assistant_subagent.md` (judul `## Bila berjalan sebagai subagent`, tanpa kata `spawn_assistant`, karena `role_specific_rules` melarangnya di file asisten): prompt yang memuat baris `Mode: subagent` berarti kamu berjalan di dalam session senior; jangan panggil `team_config()`, `report_task`, `send_message`, atau tool `Agent`, karena tool Studio tercatat atas nama senior; pakai `Folder hasil` dan `Aturan project` dari prompt; gate heavy, browser, dan akun tetap wajib; sebelum selesai lepas slot browser (`release_slot`) dan akun (`release_account`) yang kamu pegang; jawaban akhirmu adalah laporan sesuai kontrak laporan, detail panjang ke folder hasil.
  - `_senior_modes.md` (judul `## Mode asisten`): `team_config()` → `assistant_modes[<bidang>]`; hasil `spawn_assistant` dengan `spawned:true` → pane asisten, siklus lapor → review → `retire_assistant`; hasil `mode:"subagent"` → panggil tool `Agent` dengan `subagent_type` dan `prompt` persis dari hasil itu, tanpa diubah; laporan = jawaban akhir `Agent`, tidak ada `retire_assistant`; menolak = panggil `Agent` lagi dengan `subagent_type` yang sama dan prompt awal ditambah catatan revisi (id tugas dan folder hasil tetap); paling banyak `assistant_limits[<bidang>]` subagent bersamaan; mode subagent tidak menerima `branch`/`cwd`, jadi tugas yang perlu worktree sendiri dikerjakan setelah user mengubah mode bidang ke Pane; bila subagent melaporkan masih memegang slot atau akun, lepaskan dengan `release_slot`/`release_account`.
  - `team_config.rs`: kunci baru `"assistant_modes": {"fe": .., "qa": .., "be": .., "product": ..}` (semua `ASSISTANT_FIELDS`, nilai `assistant_mode(f).as_str()`).
  - `ops.rs` `SpawnAssistant`: setelah semua pemeriksaan Task 7 (peran, bidang, `kind` product, persona off/batas 0, tugas kosong/terlalu panjang, `valid_branch`) dan sebelum batas project dan gate, baca `assistant_mode(field)` dari `StudioSettings::get()` saat itu. `Pane` → alur Task 7 tanpa perubahan, hasil sukses mendapat tambahan `mode:"pane"`. `Subagent`:
    1. `branch` atau `cwd` diisi → `Err("Mode subagent memakai folder kerja senior; kosongkan branch dan cwd, atau ubah mode asisten <bidang> ke Pane di Pengaturan → Tim")`.
    2. `ensure_installed(<config dir pane senior: team.config_dir, bawaan config_dir_for(team.cwd)>, <persona asisten>)` gagal → `Err` dengan pesan `ensure_installed` apa adanya.
    3. Tanpa `limits` project, tanpa `lease_slot`, tanpa panggilan herdr, tanpa `Member`, tanpa `EV_TEAMS`. Id tugas `task_id(field, team.next_task += 1)` (disimpan ke `teams.json`), buat `<folder hasil tim>/tasks/<id>/`.
    4. `prompt = envelope(<senior pane>, <senior id>, Some(id), "<task>\n\nMode: subagent\nFolder hasil: <dir>\nAturan project: <rules_for(persona asisten) dipisah ", " atau ->\nSelesai: tulis laporan di folder hasil, lepas slot browser dan akun yang kamu pegang, lalu kembalikan laporan sesuai kontrak laporan sebagai jawaban akhir.")`.
    5. Hasil `Ok({spawned:false, mode:"subagent", subagent_type:"studio-<persona asisten>", task_id, results_dir, prompt})`. `timeout_s` diabaikan.
  - `team_tools.rs`: deskripsi `spawn_assistant` ditambah kalimat `Bila bidang diset subagent di Pengaturan, tidak ada pane yang dibuat: panggil tool Agent dengan subagent_type dan prompt dari hasilnya.`
  - TS `api.ts`: `export type AssistantMode = 'pane' | 'subagent';`, `TeamSettings.assistantModes: Record<string, AssistantMode>`. `team-settings.ts`: `TeamForm.modes: Record<Field, AssistantMode>`; `toTeamForm` mengisi keempat bidang (`s.assistantModes?.[k] ?? 'pane'`); `fromTeamForm` menulis `assistantModes` jarang (hanya bidang `subagent`); `applyPreset` tidak menyentuh `modes`.
  - `TeamSettingsForm.svelte`: fieldset baru `<legend>Jalankan asisten sebagai</legend>` tepat setelah fieldset "Batas"; satu baris per `LIMITS` dengan `<label class="num"><span>{l.label}</span><select aria-label="Jalankan {l.label} sebagai" bind:value={f.modes[l.key]}>` opsi `pane` → `Pane`, `subagent` → `Subagent`; di bawahnya `<p class="desc">Pane: session sendiri, bisa diajak bicara, bisa punya worktree. Subagent: berjalan di dalam session senior, hemat RAM, tanpa pane dan worktree, tidak dihitung ke batas asisten.</p>`.

- [ ] **Step 1: Tulis test gagal**
  - `studio::settings::assistant_mode_default_and_validate`: `default_for(None).assistant_mode("fe") == Pane`; `assistant_modes {"fe": Subagent}` → `assistant_mode("fe") == Subagent`, `assistant_mode("qa") == Pane`, `assistant_mode("designer") == Pane`; kunci `designer` → `validate` Err `Bidang designer tidak dikenal`; kunci `x` → `Bidang x tidak dikenal`.
  - `studio::settings::assistant_modes_roundtrip`: `save` dengan `{"fe": Subagent}` → `load` sama dan file memuat `"assistantModes":{"fe":"subagent"}`; file dengan `"assistantModes":{"fe":"robot"}` → `load(dir, Some(15_667)) == default_for(Some(15_667))`.
  - `studio::personas::assistant_file_is_subagent_ready`: untuk setiap asisten, blok frontmatter (antara dua `---`) hanya berisi baris berawalan `name: `, `description: `, `model: `; `name` = `studio-<id>`; tidak ada baris `tools:` atau `disallowedTools:`; `description` diawali `"Asisten Studio: hanya dipanggil senior Studio, bukan untuk delegasi otomatis. `; isi memuat `Mode: subagent` dan `release_account`; `is_managed` true.
  - `studio::personas::senior_explains_both_modes`: senior-fe, senior-qa, senior-be, senior-product memuat `mode:"subagent"`, `subagent_type`, `assistant_modes`, dan `Agent`; senior-designer dan orchestrator tidak memuat `subagent_type`. `role_specific_rules` dan `every_persona_has_body_and_rules` yang ada tetap lulus.
  - `studio::team_config::reports_assistant_modes`: settings `kuat()` + `{"fe": Subagent}` → `assistant_modes == {"fe":"subagent","qa":"pane","be":"pane","product":"pane"}`.
  - `team::ops::subagent_mode_returns_agent_call` (fixture Task 7, `assistant_modes {"fe": Subagent}`): senior-fe `spawn_assistant {task:"rapikan form login"}` → `{spawned:false, mode:"subagent", subagent_type:"studio-fe-assistant", task_id:"fe-1"}`; `results_dir` berakhir `tasks/fe-1` dan foldernya ada; `prompt` diawali `[studio from=<senior> persona=senior-fe task=fe-1] rapikan form login` dan memuat `\nMode: subagent\n`; tidak ada `workspace.create`, `worktree.create`, `agent.start`, `agent.prompt`; `list_leases()` kosong; anggota tim tidak bertambah; `teams.json` menyimpan `nextTask: 1`.
  - `team::ops::subagent_mode_ignores_full_slots`: `gate_slots {assistant:fe: 1, assistant:total: 2}`, satu asisten fe pane hidup memegang `assistant:fe`, `STUDIO.md` `limits: {fe: 1}`, lalu mode fe diubah ke subagent → `spawn_assistant {timeout_s: 5}` menjawab `mode:"subagent"` tanpa memajukan jam uji (tidak ada `Waiting`); asisten pane tetap `Working` dan tetap memegang `assistant:fe`.
  - `team::ops::subagent_mode_rejects_branch_and_cwd`: `branch "fe-1-perbaikan"` dan, terpisah, `cwd` diisi → Err persis `Mode subagent memakai folder kerja senior; kosongkan branch dan cwd, atau ubah mode asisten fe ke Pane di Pengaturan → Tim`; `next_task` tidak berubah.
  - `team::ops::subagent_mode_keeps_role_rules`: `assistant_modes` semua subagent; orchestrator → `Hanya senior yang boleh membuat asisten`; batas fe 0 → `Asisten FE dimatikan di Pengaturan`; senior-product `kind "riset"` → `subagent_type:"studio-product-research"`, tanpa kind → `Asisten product: isi kind riset atau penulis`.
  - `team::ops::subagent_mode_needs_installed_file`: file `agents/studio-fe-assistant.md` dihapus dari config dir uji → Err berisi `belum terpasang`; `next_task` tidak berubah.
  - `team-settings.test.ts`: fixture `settings` mendapat `assistantModes: { fe: 'subagent' }` (`round-trips without changes` tetap lulus); `it('reads and writes assistant modes')`: `toTeamForm(view).modes` = `{ fe: 'subagent', qa: 'pane', be: 'pane', product: 'pane' }`, lalu `fe` → `pane` dan `qa` → `subagent` → `settings.assistantModes` = `{ qa: 'subagent' }`; `it('keeps assistant modes when applying a preset')` di `describe('applyPreset')`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib studio:: team::ops` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/team-settings.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib studio:: team:: mcp::` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/team-settings.test.ts` (komponen Svelte terverifikasi oleh `tauri build` di Task 15)
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: asisten bisa dijalankan sebagai subagent`

### Task 15: Dokumentasi, verifikasi penuh, uji manual

**Files:**
- Modify: `docs/mcp.md`, `CHANGELOG.md`, `docs/manual-checklist.md`

**Interfaces:**
- Consumes: semua task sebelumnya.

- [ ] **Step 1: Dokumentasi.** `docs/mcp.md`: tool `spawn_senior`, `spawn_assistant`, `retire_assistant`, `send_message`, `report_task`, `record_triage`, argumen `persona` di `queue_task`, mode asisten subagent (jawaban `spawn_assistant` `mode:"subagent"`, lalu tool `Agent`; tanpa slot asisten, tanpa lapor/pensiun, `branch`/`cwd` ditolak), format amplop, aturan "approval hanya dari user", hook dan contoh pesan tolaknya. `CHANGELOG.md` `[Unreleased]` → "Ditambahkan": tim epic/bugfix dari "Tim baru…", asisten per tugas dengan slot `assistant:<bidang>`, `send_message` beramplop (tertunda sampai penerima idle), lapor → review → pensiun (otomatis setelah 30 menit), triage tim bugfix, hook gate heavy/browser, `queue_task` berpersona, opsi "Jalankan asisten sebagai: Pane / Subagent" per bidang di Pengaturan → Tim. `docs/manual-checklist.md`: langkah uji manual di bawah.
- [ ] **Step 2: Verifikasi penuh**
  Run: `HEAVY="herdr-shell-cli heavy --" pnpm ci:local`
  Expected: vitest PASS, cargo test PASS, `tauri build --debug --no-bundle` sukses.
- [ ] **Step 3: Uji manual** (build debug, session uji, repo uji dengan `STUDIO.md` generik berisi `heavy_commands: ["cargo test"]`, persona terpasang di config dir uji):
  1. "Tim baru…" bugfix → space `bugfix` dengan orchestrator + Senior FE/QA/BE; setiap pane menjalankan `claude --agent studio-…` dan memanggil `team_config`.
  2. Di pane orchestrator minta "bagi tugas X ke Senior FE" → pane Senior FE menerima teks berawalan `[studio from=… persona=orchestrator`; kirim saat Senior FE sedang bekerja → pesan baru masuk setelah giliran selesai.
  3. Senior FE `spawn_assistant` → space `bugfix · fe-1`, status bar `assistant:fe` terpakai; asisten mencoba `cargo test` → ditolak hook dengan saran `adinverse-studio-cli heavy -- cargo test`.
  4. Asisten `report_task` → Senior FE menerima laporan; tunggu 30 menit (atau ubah jam lewat build debug) → asisten dipensiunkan otomatis dan notifikasi muncul; slot asisten kembali bebas.
  5. Palet "Tutup tim bugfix" → semua pane tim tertutup, folder hasil tetap ada.
  6. Pengaturan → Tim → "Jalankan asisten sebagai": Asisten FE = Subagent, Simpan → Senior FE `spawn_assistant` → tidak ada space baru, Senior FE memanggil tool `Agent` dengan `subagent_type` `studio-fe-assistant`; subagent mencoba `cargo test` → ditolak hook dengan saran yang sama; jawaban akhir subagent berupa laporan dan file laporan ada di `tasks/fe-<n>/`; status bar `assistant:fe` tidak berubah.
- [ ] **Step 4: Commit** `docs: tim persona di MCP, changelog, dan checklist manual`
