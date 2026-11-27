# Adinverse Studio — Mode Full Auto (mode tim, `request_approval`, Makefile tim, daftar izin, lingkup, rem darurat) — Implementation Plan (3c)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Cross-plan notes:**
- Skema `STUDIO.md` `auto` (termasuk `auto.targets`, validasi `auto.external`/`auto.targets`/`auto.makefile`, `ProjectLayer::external_targets`/`makefile_path`) sudah dibuat 3a-1 Task 8; Task 1 di sini tidak lagi menyunting `project.rs`.
- Urutan 3a-1 → 3a-2 → 3b → 3c: sidebar Studio sudah ada. Plan ini **memasang** `ApprovalList.svelte` di bagian "Agent butuh kamu" di `Sidebar.svelte` (keputusan controller) dan menambah item Jeda/mode ke `teamMenu` 3b (Task 11).
- `autoBadge` tidak dibuat ulang: Task 10 memperluas `autoBadge` milik 3b di `src/lib/studio-sidebar.ts`. Tipe TS `TeamMode` dan `Team.mode` sudah ada dari 3a-2/3b; Task 5 hanya menambah `paused`, `auto`, `approvals`.
- `TeamMessageEvent`, `Member.currentTask` (3a-2/3b) tidak diubah plan ini.

**Goal:** Setiap tim punya mode Manual atau Full auto; tindakan keluar hanya lewat target Makefile tim yang diloloskan hook setelah `request_approval` (otomatis untuk target di daftar izin saat full auto, selain itu lewat klik user di daftar approval); tim full auto berjalan sampai lingkupnya (daftar plan, epic, query tracker) habis, termasuk menunggu QA perusahaan lewat pengingat Studio; tanda `AUTO`, jejak, ringkasan harian, dan rem darurat "Jeda".

**Architecture:** Submodul baru `src-tauri/src/team/auto/` (murni + metode `TeamService`): kebijakan (snapshot daftar izin, pola, isi Makefile tim saat mode dipilih), lingkup dan butir, approval dan grant sekali pakai, jejak `jejak.jsonl`. Hook `PreToolUse` dari 3a-2 mendapat aturan ketiga `ExternalRule` (di `src-tauri/src/cli/hook_external.rs`) yang membaca `teams.json` secara lokal untuk mode tim pane dan menukar grant lewat permintaan kontrol baru `Request::ConsumeGrant` ke GUI. Pengingat QA dan ringkasan harian menumpang `TeamService::tick` (loop sampel memori 3a-2), tanpa polling baru. UI 3c minimal: dialog mode, dialog approval, aksi palet, kotak centang daftar izin di Pengaturan → Tim, `ApprovalList.svelte` dipasang di bagian "Agent butuh kamu" sidebar 3b, item Jeda/mode di menu tim 3b, dan `autoBadge` 3b diperluas dengan `AUTO · jeda`/`AUTO · selesai`.

**Tech Stack:** Rust (Tauri 2, tokio, serde, shell-words), Svelte 5 + TypeScript, Vitest, cargo test.

**Spec:** `docs/superpowers/specs/2026-11-27-adinverse-studio-personas-design.md` — "Bagian 3 → Mode otomatis" (seluruhnya), "Bagian 4 — Lapisan project" (`auto`, `## Definisi selesai`, `## Alur QA`), "Keputusan setelah review builder" no. 1 (hook milik aplikasi), "Pesan antar pane" (approval hanya dari user). Bergantung pada (belum diimplementasi, API di bawah dianggap ada): plan `docs/superpowers/plans/2026-11-28-adinverse-studio-p2-gates.md` (`LeaseHolder`, `GateService::release_holder`, `Reply::Json` lewat 3a-1), plan 3a-1 (`ProjectLayer`, `AutoConfig`, `MAKE_TARGETS`, `TeamSettings`, `StudioSettings`, `load_layer`, `repo_key`, `CallerInfo`, `team_config`, `TeamSettingsForm`, prompt `src-tauri/src/studio/prompts/*.md`), plan 3a-2 (`Team`, `Member`, `TeamMode`, `TeamsFile`, `TeamService` dengan `handle`, `send_studio`, `tick`, `retire`, `create_team`, `spawn_senior`, `spawn_assistant`, `TeamOp`, `Request::Team`, `team_call`, `HookRule`/`evaluate`/`segments`/`matches`, `run_pre_tool_use`, `TeamNewDialog.svelte`). Juga bergantung pada plan 3b (`.superpowers/plans-draft/2026-11-28-adinverse-studio-p3b-sidebar-studio.md`, dikerjakan sebelum plan ini): `autoBadge` dan render tag `AUTO`/cincin putus-putus (`studio-sidebar.ts`, `TeamItem.svelte`), `teamMenu` (`menus.ts`), `StudioRoster.svelte`, bagian "Agent butuh kamu" di `Sidebar.svelte`, tipe TS `TeamMode`.

## Rulings

- Ruling: daftar izin yang berlaku disimpan Studio di `team.json` (`auto_allow[<repo_key>]`, kotak centang Pengaturan, bawaan kosong); `auto.external` di `STUDIO.md` hanya ditampilkan sebagai saran dengan tombol "Pakai saran" — `STUDIO.md` ada di repo dan bisa disunting agent, daftar izin tidak boleh bisa diperluas agent sendiri — biaya: dua tempat yang mirip; user harus menyalin saran sekali.
- Ruling: saat mode full auto dipilih (atau tim dibuat full auto), Studio menyimpan snapshot `AutoPolicy` di tim: daftar izin, `external_patterns`, path Makefile tim kanonik, dan **isi** Makefile (maks 64 KB); perubahan `STUDIO.md`/daftar izin baru berlaku saat mode dipilih ulang; Makefile yang isinya beda dari snapshot → `make` tim ditolak dan entri "Makefile tim berubah" masuk daftar approval (setujui = snapshot ulang) — agent tidak bisa menulis ulang tindakan keluar di tengah jalan — biaya: user perlu satu klik setelah mengubah Makefile sendiri.
- Ruling: grant dari approval berlaku **sekali**, 10 menit (`GRANT_TTL_MS = 600_000`), terikat ke (session, pane, target, args persis); grant hanya di memori GUI (hilang saat restart, approval pending disimpan di `teams.json`) — approval tidak bisa dipakai ulang untuk tindakan lain — biaya: agent yang lambat harus meminta ulang.
- Ruling: approval untuk target di luar daftar izin hanya lahir dari klik user di daftar approval (dialog/sidebar); orchestrator yang meneruskan "user sudah setuju" tidak bisa membuat grant — Studio tidak bisa membedakan ketikan user dari teks agent — biaya: satu klik tambahan walau user sudah mengetik "ya" di pane orchestrator.
- Ruling: `request_approval` tidak menahan panggilan: menjawab `approved` (dengan perintah persis) atau `pending` (dengan id); keputusan user dikirim ke pane peminta sebagai pesan Studio — tanpa panggilan MCP yang menggantung berjam-jam — biaya: agent harus menunggu pesan, bukan hasil tool.
- Ruling: kebijakan hook tindakan keluar (fail-closed), di pane herdr dengan `STUDIO.md`, mode apa pun: segmen yang diawali pola keluar (bawaan `git push`, `git send-email`, `gh pr`, `gh issue`, `gh release`, `gh api`, `glab mr`, `glab api` ∪ `auto.external_patterns` ∪ pola snapshot) ditolak, setelah membuka pembungkus (`sh|bash|zsh|dash|ksh -c` rekursif maks 3, `eval`, `xargs`, `nohup`, `timeout`, `exec`, `setsid`, `stdbuf`, `env`) dan opsi global git (`-C`, `-c`, `--git-dir` …); `git -c alias.*` dan `git config … alias.*` ditolak; di **full auto** tambahan: kata pola di mana pun dalam teks perintah, subperintah git yang bukan bawaan (alias), input hook yang tidak terbaca, dan `teams.json` rusak → tolak — spec + permintaan fail-closed — biaya: `grep "git push" docs` ditolak di pane full auto; pengguna mengganti kata.
- Ruling: panggilan Makefile tim hanya lolos dalam bentuk ketat: satu-satunya segmen perintah, tanpa awalan `VAR=`, program `make`/`gmake`, opsi hanya `-f/--file/--makefile`, `-C/--directory`, `-s/--silent/--quiet`, `--no-print-directory`, tepat satu target terdaftar (katalog ∪ `auto.targets`), args `NAMA=nilai` dengan nama `^[A-Z][A-Z0-9_]{0,31}$` di luar daftar terlarang (`MAKEFLAGS`, `MAKEFILES`, `GNUMAKEFLAGS`, `MFLAGS`, `MAKEOVERRIDES`, `MAKE`, `SHELL`, `MAKESHELL`, `VPATH`, `GPATH`) dan nilai `^[A-Za-z0-9._/:@+,-]{0,200}$`; Makefile dikenali lewat `canonicalize` (symlink ikut) — `--eval`, `$(shell …)`, dan injeksi shell lewat nilai variabel menjalankan kode di luar target — biaya: teks panjang (isi komentar tracker) harus lewat `BODY_FILE=<path>`.
- Ruling: batas jaminan: hook adalah pagar untuk agent yang keliru, bukan sandbox untuk agent jahat; script/Makefile lain milik agent yang memanggil `git push` di dalamnya tidak terlihat oleh hook dan dinyatakan di `docs/mcp.md` — Claude Code hanya memberi teks perintah ke hook — biaya: risiko sisa ditanggung dengan kredensial push yang dibatasi di sisi project.
- Ruling: target di Makefile tim yang tidak terdaftar sebagai tindakan keluar ditolak hook ("bukan tindakan keluar terdaftar"); `STUDIO.md` mendapat kunci `auto.targets` untuk target tambahan project — semua yang lewat Makefile tim diperlakukan sebagai tindakan keluar (fail-closed) — biaya: target bantu (mis. `lint`) harus di Makefile lain.
- Ruling: lingkup disimpan sebagai butir (`id`, `judul`, status `antre|kerja|nunggu_qa|selesai|buntu`); daftar plan diisi saat tim dibuat, epic dan query diisi orchestrator sekali lewat `auto_set_items` (panggilan kedua ditolak); plan wajib berurutan (`kerja` ditolak bila plan sebelumnya belum `selesai`); semua `selesai` → Studio menulis `laporan-akhir.md`, notifikasi, tim `finished` (`AUTO · selesai`), tool kerja baru ditolak — spec "diambil sekali saat mulai", "berurutan" — biaya: query yang salah harus diulang dengan tim baru.
- Ruling: pengingat QA perusahaan = pesan Studio ke orchestrator setiap `qa_check_min` (bawaan 30, 5–240) selama ada butir `nunggu_qa`, dihitung di `TeamService::tick`; Jeda = tolak `spawn_*`, tolak `send_message` arah `tugas`, tahan semua pesan agent di kotak keluar (pesan Studio tetap lewat), cabut semua grant, `request_approval` → `rejected`; pane yang sedang bekerja tidak diinterupsi — spec "Jeda" + tanpa loop baru — biaya: langkah yang sedang jalan selesai dulu sebelum tim benar-benar diam.
- Ruling: label `[auto] <label>` di pane herdr lewat RPC `pane.report_metadata {pane_id, source:"adinverse-studio", title}` (nama metode diverifikasi di Task 5; gagal → abaikan + catat stderr) — tanda auto tidak boleh membuat peluncuran gagal — biaya: label bisa hilang di versi herdr yang tidak mendukung.

## Global Constraints

- Semua perintah cargo/pnpm/vitest lewat `herdr-shell-cli heavy --` dengan `CARGO_BUILD_JOBS=2`, test di-scope, mis. `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::auto`, `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/team-auto.test.ts`. Jangan ubah profil build Cargo. Jangan jalankan dua build Rust bersamaan.
- Pesan commit bahasa Indonesia, diakhiri baris `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Teks UI, error, dan pesan Studio bahasa Indonesia.
- Tidak ada data klien (nama perusahaan, kunci tiket, nama orang, status tracker khas klien). Contoh generik: tim `epic-toko`, target `push`, Makefile `ops/studio.mk`, query `status = "Dikerjakan" AND assignee = saya`.
- TDD; satu commit per task, bisa direview sendiri. Tidak ada dependensi crate baru.
- Identitas pemanggil selalu `LeaseHolder::from_origin` (env pane); argumen tidak pernah menentukan pane peminta.
- Katalog target persis: `push`, `open-pr`, `merge-shared`, `merge-release`, `tracker-comment`, `tracker-transition`, `tracker-create`, `upload-evidence` (`MAKE_TARGETS`, 3a-1).
- Kebijakan fail-closed (Ruling 6, 7) berlaku persis; setiap ragu di jalur tindakan keluar = tolak. Di luar jalur itu, hook 3a-2 tetap fail-open.
- Event: `teams-changed` (3a-2) membawa `mode`, `paused`, `auto`; event baru `approvals-changed` `{approvals: ApprovalEntry[]}` (pending saja, semua tim).
- Plan ini hanya menyunting `src/components/Sidebar.svelte` untuk memasang `ApprovalList` di bagian "Agent butuh kamu" (Task 11); `SpaceGroup.svelte`, `SpaceItem.svelte`, `AgentList.svelte` tidak disentuh.

## Review Focus

1. **Bypass Makefile tim**: `make -f ops/studio.mk push BRANCH='$(shell id)'`, `make --eval='x:;id' -f ops/studio.mk push`, `MAKEFLAGS=-e make -f ops/studio.mk push`, symlink `x.mk → ops/studio.mk` lalu `make -f x.mk push`, `make -f ops/studio.mk push open-pr`, `true && make -f ops/studio.mk push` → semuanya ditolak walau grant ada. (Task 3: `rejects_injection_forms`; Task 8: `symlinked_makefile_needs_grant`)
2. **Pola keluar tersamar**: `git -C . push`, `bash -c "git push origin x"`, `eval git push`, `xargs git push < f`, `FOO=1 timeout 5 gh pr create`, `git -c alias.p=push p` → ditolak di mode apa pun; `rg "git push" docs` lolos di Manual, ditolak di Full auto. (Task 8: `disguised_patterns`, `anywhere_only_in_auto`)
3. **Approval disetujui lalu tim dijeda sebelum `make` dijalankan** → grant dicabut, hook menolak; setelah dilanjutkan, agent harus meminta ulang. (Task 6: `pause_revokes_grants`)
4. **Agent menyunting `STUDIO.md` (menambah `push` ke `auto.external`, menghapus pola) atau Makefile tim di tengah full auto** → daftar izin dan pola tim tetap dari snapshot; Makefile beda → `make` ditolak + satu entri "Makefile tim berubah" (tidak berulang per percobaan). (Task 6: `makefile_change_blocks_once`; Task 8: `snapshot_patterns_survive_studio_edit`)
5. **GUI restart dengan butir `nunggu_qa` dan approval pending** → tim, butir, approval pending kembali dari `teams.json`; grant lama tidak berlaku; pengingat QA melanjutkan dari `last_qa_check_ms`. (Task 7: `restart_keeps_scope_and_pending`)

---

### Task 1: Daftar izin di Pengaturan dan syarat full auto

**Files:**
- Modify: `src-tauri/src/studio/settings.rs`
- Create: `src-tauri/src/team/auto/mod.rs`, `src-tauri/src/team/auto/policy.rs`
- Modify: `src-tauri/src/team/mod.rs` (`pub mod auto;`)

**Interfaces:**
- Consumes: `AutoConfig` (dengan `targets`), `ProjectLayer::external_targets`, `ProjectLayer::makefile_path`, `MAKE_TARGETS`, `parse_studio` (3a-1 Task 8, skema dan validasi `auto` sudah lengkap di sana); `TeamSettings` (3a-1 Task 3); `repo_key` (3a-1 Task 9).
- Produces:
  - `TeamSettings` mendapat `#[serde(default)] pub auto_allow: BTreeMap<String, Vec<String>>` (kunci `repo_key`); `validate` menolak nama yang tidak berpola target → `Target <t> tidak valid`.
  - `team::auto::policy`:
    - `pub const BUILTIN_EXTERNAL: &[&str] = &["git push", "git send-email", "gh pr", "gh issue", "gh release", "gh api", "glab mr", "glab api"];`
    - `pub const MAX_MAKEFILE_BYTES: usize = 65_536;`
    - `#[serde(rename_all = "camelCase")] pub struct AutoPolicy { pub allow: Vec<String>, pub targets: Vec<String>, pub patterns: Vec<String>, pub makefile: String, pub makefile_text: String, pub taken_ms: u64 }`
    - `pub fn full_auto_blockers(enabled: bool, layer: Option<&ProjectLayer>) -> Vec<String>` — urutan dan teks persis: `Fitur tim belum aktif di Pengaturan`; `STUDIO.md tidak ditemukan untuk project ini`; `STUDIO.md punya error: <error pertama>`; `Bagian '## Definisi selesai' tidak ada di STUDIO.md`; `auto.makefile belum diisi di STUDIO.md`; `Makefile tim tidak ditemukan: <path>`; `Makefile tim lebih dari 64 KB`.
    - `pub fn take_policy(layer: &ProjectLayer, allow: &[String], now_ms: u64) -> Result<AutoPolicy, String>` — `allow` disaring ke `external_targets` (yang tidak dikenal dibuang), `patterns` = `BUILTIN_EXTERNAL` ∪ `auto.external_patterns` (urut, unik), `makefile` = `canonicalize`, `makefile_text` = isi file; error = blocker pertama.

- [ ] **Step 1: Tulis test gagal**
  - `studio::settings::auto_allow_roundtrip`: `auto_allow {"/r": ["push"]}` save → load sama; `["Push!"]` → Err `Target Push! tidak valid`; `team.json` lama tanpa kunci → `auto_allow` kosong.
  - `team::auto::policy::blockers_in_order`: `enabled false` → hanya baris pertama; layer tanpa `## Definisi selesai` → `Bagian '## Definisi selesai' tidak ada di STUDIO.md`; tanpa `auto.makefile`; Makefile tidak ada (tempdir); Makefile 70 KB → teks persis Interfaces; layer lengkap → kosong.
  - `team::auto::policy::take_policy_filters_and_snapshots`: `allow ["push", "hapus-semua"]` → `allow == ["push"]`; `patterns` memuat `git push` dan pola project `./scripts/rilis.sh`; `makefile_text` == isi file; Makefile lewat symlink → `makefile` path asli.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib studio::settings team::auto::policy`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: daftar izin full auto per project`

### Task 2: Model mode, lingkup, approval, dan grant (murni)

**Files:**
- Modify: `src-tauri/src/team/model.rs`
- Create: `src-tauri/src/team/auto/scope.rs`, `src-tauri/src/team/auto/approvals.rs`

**Interfaces:**
- Consumes: `Team`, `TeamMode`, `TeamsFile` (3a-2 Task 2); `AutoPolicy` (Task 1).
- Produces:
  - `TeamMode { #[default] Manual, FullAuto }` (`"manual"`, `"fullAuto"`); varian tidak dikenal tetap → `Manual`. Test 3a-2 `unknown_mode_reads_as_manual` diubah memakai `"mode":"turbo"`.
  - `Team` mendapat `#[serde(default)] pub paused: bool`, `#[serde(default)] pub auto: Option<AutoRun>`, `#[serde(default)] pub approvals: Vec<ApprovalEntry>`. `TeamsFile` mendapat `#[serde(default)] pub digest_day: Option<String>` (`YYYY-MM-DD`).
  - `scope.rs`:
    - `#[serde(rename_all = "lowercase")] pub enum ScopeKind { Plans, Epic, Query }`
    - `#[serde(rename_all = "snake_case")] pub enum ItemState { Antre, Kerja, NungguQa, Selesai, Buntu }` (wire `antre`, `kerja`, `nunggu_qa`, `selesai`, `buntu`).
    - `#[serde(rename_all = "camelCase")] pub struct ScopeItem { pub id: String, pub title: String, pub state: ItemState, pub note: Option<String>, pub commit: Option<String>, pub pr: Option<String>, pub qa: Option<String>, pub updated_ms: u64 }`
    - `#[serde(rename_all = "camelCase")] pub struct AutoRun { pub scope: ScopeKind, pub source: String, pub items: Vec<ScopeItem>, pub items_set: bool, pub qa_check_min: u32, pub last_qa_check_ms: u64, pub finished: bool, pub policy: AutoPolicy }` (`source` = daftar path plan dipisah baris, kunci epic, atau teks query).
    - `#[serde(rename_all = "camelCase")] pub struct ScopeReq { pub kind: ScopeKind, pub source: String, pub qa_check_min: Option<u32> }`
    - `pub fn validate_scope(req: &ScopeReq, team_kind: TeamKind) -> Result<(Vec<ScopeItem>, u32), String>` — `source` kosong → `Lingkup wajib diisi`; `Epic` di tim bugfix → `Lingkup epic hanya untuk tim epic`; `Plans`: satu path per baris, 1–50, baris kosong dibuang → butir `plan-1..n` berstatus `antre`, `items_set = true`; > 50 → `Maks 50 plan`; `Epic`/`Query` → butir kosong; `qa_check_min` di luar 5–240 → `Interval cek QA 5 sampai 240 menit`; bawaan 30.
    - `pub fn set_items(run: &mut AutoRun, items: Vec<(String, String)>, now: u64) -> Result<usize, String>` — `items_set` → `Butir lingkup sudah diambil saat mulai`; 0 atau > 200 → `Butir harus 1 sampai 200`; id ganda/kosong → `Id butir ganda atau kosong: <id>`.
    - `pub fn progress(run: &mut AutoRun, id: &str, state: ItemState, note: Option<String>, commit: Option<String>, pr: Option<String>, qa: Option<String>, now: u64) -> Result<Progress, String>` — butir tidak ada → `Butir <id> tidak ada`; `finished` → `Lingkup sudah selesai`; `Plans` dan `Kerja` sementara butir sebelumnya bukan `Selesai` → `Plan berurutan: selesaikan <id sebelumnya> dulu`; `Buntu` tanpa `note` → `Butir buntu wajib berisi pertanyaan di note`; `Antre` sebagai tujuan → `Status antre hanya dari Studio`; field kosong tidak menimpa nilai lama. `pub enum Progress { Updated, BecameStuck, LeftStuck, AllDone }`.
    - `pub fn allow_warnings(allow: &[String], scope: ScopeKind) -> Vec<String>` — `merge-release` ada → `merge-release menggabungkan ke branch rilis tanpa kamu`; scope `Epic`/`Query` dan salah satu dari `merge-shared`, `tracker-transition`, `tracker-comment` tidak ada → `Serah terima ke QA perusahaan akan berhenti di daftar approval (izinkan merge-shared, tracker-transition, tracker-comment)`.
    - `pub fn final_report(team: &str, run: &AutoRun, at: &str) -> String` — `# Laporan akhir <tim>`, `Waktu: <at>`, `Lingkup: <plans|epic|query> — <source baris pertama>`, tabel `| Butir | Judul | Hasil | Commit | PR | QA |` satu baris per butir (`-` untuk kosong, `|` di teks di-escape).
  - `approvals.rs`:
    - `pub const GRANT_TTL_MS: u64 = 600_000;`
    - `#[serde(rename_all = "camelCase")] pub enum ApprovalKind { Action, Decision, MakefileChanged }`
    - `#[serde(rename_all = "camelCase")] pub struct ApprovalEntry { pub id: String, pub session: String, pub team: String, pub pane: String, pub persona: String, pub kind: ApprovalKind, pub target: Option<String>, pub args: Vec<String>, pub summary: String, pub item: Option<String>, pub created_ms: u64 }`
    - `pub struct Grant { pub id: String, pub session: String, pub team: String, pub pane: String, pub target: String, pub args: Vec<String>, pub by_user: bool, pub expires_ms: u64 }`
    - `#[derive(Default)] pub struct GrantBook { … }` dengan `issue(&mut self, g: Grant)`, `consume(&mut self, session, pane, target, args: &[String], now) -> Result<Grant, String>` (tidak ada → `Tidak ada approval untuk <target> dengan argumen ini; panggil request_approval dulu`; kedaluwarsa dibuang lalu pesan yang sama), `revoke_team(&mut self, session, team) -> usize`, `revoke_pane(&mut self, session, pane) -> usize`.
    - `pub fn approval_id(n: u64) -> String` — `ap<n>`.

- [ ] **Step 1: Tulis test gagal**
  - `team::model::full_auto_roundtrip`: tim `FullAuto` + `AutoRun` + satu `ApprovalEntry` → JSON → sama; `"mode":"turbo"` → `Manual`; JSON 3a-2 tanpa `paused`/`auto`/`approvals` terbaca.
  - `scope::validate_cases`: plans `"a.md\n\nb.md"` → 2 butir `plan-1`, `plan-2` `antre`; 51 baris → Err; epic di bugfix → Err; `qa_check_min 4` → Err; `None` → 30.
  - `scope::set_items_once`: pertama Ok(2); kedua Err `sudah diambil`; id ganda → Err.
  - `scope::plans_in_order`: `plan-2` → `kerja` sebelum `plan-1` selesai → Err `Plan berurutan: selesaikan plan-1 dulu`; urutan benar Ok.
  - `scope::progress_transitions`: `buntu` tanpa note → Err; `buntu` dengan note → `BecameStuck`; lalu `kerja` → `LeftStuck`; semua `selesai` → `AllDone`; setelah `finished` → Err `Lingkup sudah selesai`; `note None` tidak menghapus note lama.
  - `scope::allow_warnings_cases`: `(["push"], Query)` memuat `Serah terima ke QA perusahaan`; `(["merge-release", "merge-shared", "tracker-transition", "tracker-comment"], Epic)` hanya peringatan `merge-release`; `([], Plans)` kosong.
  - `scope::final_report_table`: dua butir, satu dengan PR berisi `|` → baris tabel ter-escape, kolom kosong `-`.
  - `approvals::grant_is_single_use_and_bound`: issue (s, p1, push, `["BRANCH=fe-1"]`) → consume dengan args `["BRANCH=main"]` Err; pane p2 Err; args benar Ok; consume kedua Err; grant lain lewat `GRANT_TTL_MS` → Err; `revoke_team` menghapus grant tim itu saja.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::model team::auto`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: model mode full auto, lingkup, dan approval`

### Task 3: Parser panggilan Makefile tim (murni)

**Files:**
- Create: `src-tauri/src/team/auto/makecall.rs`

**Interfaces:**
- Consumes: `shell_words`.
- Produces:
  - `pub const DENY_VARS: &[&str] = &["MAKEFLAGS", "MAKEFILES", "GNUMAKEFLAGS", "MFLAGS", "MAKEOVERRIDES", "MAKE", "SHELL", "MAKESHELL", "VPATH", "GPATH"];`
  - `pub fn validate_args(args: &[String]) -> Result<(), String>` — tiap item `NAMA=nilai`; nama tidak berpola `^[A-Z][A-Z0-9_]{0,31}$` → `Argumen <a> harus NAMA=nilai (huruf besar)`; nama di `DENY_VARS` → `Variabel <N> tidak boleh diisi`; nilai tidak berpola `^[A-Za-z0-9._/:@+,-]{0,200}$` → `Nilai <N> hanya boleh huruf, angka, . _ / : @ + , -; teks panjang lewat file (mis. BODY_FILE=<path>)`; nama ganda → `Variabel <N> diisi dua kali`; > 10 item → `Maks 10 argumen`.
  - `#[derive(Debug, PartialEq)] pub struct MakeCall { pub makefile: PathBuf, pub target: String, pub args: Vec<String> }`
  - `pub fn parse_make(words: &[String], cwd: &Path) -> Option<Result<MakeCall, String>>` — `None` bila kata pertama ber-basename bukan `make`/`gmake`. Opsi yang diterima: `-f X`, `-fX`, `--file=X`, `--file X`, `--makefile=X`, `-C D`, `-CD`, `--directory=D`, `-s`, `--silent`, `--quiet`, `--no-print-directory`; opsi lain → `Err("Opsi make <o> tidak diizinkan untuk Makefile tim")` (dikembalikan apa adanya; pemanggil hanya memakai error ini bila Makefile-nya Makefile tim). Tanpa `-f`: Makefile = file pertama yang ada dari `GNUmakefile`, `makefile`, `Makefile` di dir efektif. Path → `canonicalize`, gagal → normalisasi leksikal absolut. Kata tanpa `=` = target; kata `X=Y` = args; target 0 atau > 1 → `Err("Satu target per panggilan Makefile tim")`.
  - `pub fn command_for(makefile: &str, target: &str, args: &[String]) -> String` — `make -f <quote_path(makefile)> <target> <args…>`.

- [ ] **Step 1: Tulis test gagal** (tempdir berisi `ops/studio.mk` dan `Makefile`):
  - `parses_plain_forms`: `make -f ops/studio.mk push BRANCH=fe-1` (cwd repo) → `MakeCall { makefile: <repo>/ops/studio.mk kanonik, target: "push", args: ["BRANCH=fe-1"] }`; `gmake --file=ops/studio.mk -s open-pr`; `make -C ops -f studio.mk push`; `make push` dengan `Makefile` di cwd → makefile `<repo>/Makefile`; `ls -la` → `None`.
  - `rejects_injection_forms`: `make --eval=x:;id -f ops/studio.mk push` → Err `Opsi make --eval=x:;id tidak diizinkan`; `make -e -f ops/studio.mk push` → Err; `make -f ops/studio.mk push open-pr` → Err `Satu target`; `make -f ops/studio.mk` → Err `Satu target`.
  - `validate_args_cases`: `BRANCH=fe-1` Ok; `branch=x` Err; `SHELL=/bin/sh` Err `Variabel SHELL tidak boleh diisi`; `BRANCH=$(shell id)` Err; `MSG=a b` Err; `BRANCH=x` dua kali Err; 11 item Err.
  - `symlink_resolves`: `x.mk → ops/studio.mk` → `parse_make(make -f x.mk push)` makefile == path asli.
  - `command_quotes_path`: makefile dengan spasi → `make -f '/a b/studio.mk' push BRANCH=fe-1`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::auto::makecall`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus.** Expected: 5 passed.
- [ ] **Step 5: Commit** `feat: parser panggilan Makefile tim`

### Task 4: Jejak tindakan dan ringkasan harian (murni + I/O tipis)

**Files:**
- Create: `src-tauri/src/team/auto/audit.rs`

**Interfaces:**
- Consumes: `datafile` (yang ada).
- Produces:
  - `pub const AUDIT_FILE: &str = "jejak.jsonl";`
  - `#[serde(rename_all = "camelCase")] pub struct AuditLine { pub at: String /* RFC 3339 lokal */, pub pane: String, pub persona: String, pub action: String, pub args: Vec<String>, pub summary: String, pub by: String /* "auto" | "user" */, pub result: String /* "diizinkan" | "ditolak" | "dijalankan" | "ok" | "gagal" | "dicabut" */, pub note: Option<String>, pub approval: Option<String> }`
  - `pub fn append(results_dir: &Path, line: &AuditLine) -> io::Result<()>` — satu baris JSON + `\n`, `O_APPEND`, membuat folder bila belum ada.
  - `pub fn day_counts(results_dir: &Path, day: &str) -> io::Result<(usize, usize)>` — (jumlah baris `by:"auto"` dengan `result:"dijalankan"` pada hari itu, jumlah baris `result:"gagal"` hari itu); baris rusak dilewati.
  - `pub fn digest_text(per_team: &[(String, usize, usize)], day: &str) -> Option<(String, String)>` — total dijalankan 0 → `None`; selain itu judul `Ringkasan full auto <day>`, isi satu baris per tim `<tim>: <n> tindakan otomatis, <g> gagal`.

- [ ] **Step 1: Tulis test gagal**
  - `audit::append_and_count`: tiga baris (dua `auto/dijalankan` hari D, satu `user/dijalankan` hari D) + satu baris rusak + satu baris hari D-1 → `day_counts(D) == (2, 0)`.
  - `audit::digest_skips_empty`: semua 0 → `None`; `[("epic-toko", 3, 1)]` → judul dan isi persis.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::auto::audit`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus.** Expected: 2 passed.
- [ ] **Step 5: Commit** `feat: jejak tindakan otomatis tim`

### Task 5: Ganti mode, jeda/lanjut, tim baru full auto, label `[auto]`

**Files:**
- Create: `src-tauri/src/team/auto/service.rs`
- Modify: `src-tauri/src/team/service.rs` (`NewTeam`, `create_team`, `GrantBook` di struct), `src-tauri/src/team/ops.rs` (`spawn_senior`, `spawn_assistant`: cek jeda/selesai + label), `src-tauri/src/team/messages.rs` atau tempat `deliver_ready` (tahan pesan tim dijeda), `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: Task 1, 2; `TeamService` (`send_studio`, `view`, simpan + `EV_TEAMS`), `StudioSettings`, `load_layer`, `repo_key`, `HerdrApi`.
- Produces:
  - `NewTeam` mendapat `#[serde(default)] pub mode: TeamMode, #[serde(default)] pub scope: Option<ScopeReq>`. `create_team` dengan `FullAuto`: periksa seperti `set_mode` **sebelum** panggilan herdr apa pun.
  - `impl TeamService` (di `auto/service.rs`):
    - `pub async fn set_mode(self: &Arc<Self>, session: &str, name: &str, mode: TeamMode, scope: Option<ScopeReq>) -> Result<ModeResult, String>`; `#[serde(rename_all = "camelCase")] pub struct ModeResult { pub team: Team, pub warnings: Vec<String> }`. Ke `FullAuto`: blocker (`full_auto_blockers` atas `load_layer(team.cwd)`) → `Err(<baris-baris blocker dipisah "; ">)`; `scope` wajib bila `team.auto` belum ada (`Pilih lingkup untuk mode full auto`), boleh menggantikan lingkup lama hanya bila lama `finished`; policy = `take_policy(layer, auto_allow[repo_key])`; `warnings = allow_warnings`. Pesan Studio ke setiap anggota hidup: `Mode tim sekarang Full auto. Tindakan yang jalan sendiri: <allow atau "tidak ada">. Panggil team_config() untuk aturan mode ini.`; orchestrator juga menerima `Tulis ulang ringkasan '## Definisi selesai' ke laporan-awal.md di folder hasil tim, lalu mulai lingkup: <scope> <source baris pertama>.` Ke `Manual`: `auto` tetap (butir tersimpan), grant tim dicabut (`dicabut` di jejak), pesan `Mode tim sekarang Manual: tanya user untuk acc hasil, revisi, dan merge.`
    - `pub fn pause(self: &Arc<Self>, session, name) -> Result<Team, String>` — `paused = true`, `revoke_team`, pesan Studio ke semua anggota hidup: `Tim dijeda oleh user. Selesaikan langkah yang sedang jalan, jangan mulai tugas baru, tunggu pesan lanjut.`; sudah dijeda → Ok tanpa pesan ulang.
    - `pub fn resume(self: &Arc<Self>, session, name) -> Result<Team, String>` — `paused = false`, pesan `Tim dilanjutkan.`
    - `pub(crate) fn guard_work(team: &Team) -> Result<(), String>` — `paused` → `Tim <n> dijeda`; `auto.finished` → `Tim <n> sudah selesai`. Dipanggil di awal `spawn_senior`, `spawn_assistant`, dan `send_message` arah `tugas`.
    - `deliver_ready`: penerima anggota tim `paused` → hanya pesan berawalan `[studio from=studio ` yang dikirim; sisanya tetap di antrean.
    - `pub(crate) async fn apply_auto_label(&self, session: &str, team: &Team, member: &Member)` — `FullAuto` → `pane.report_metadata {pane_id, source: "adinverse-studio", title: "[auto] <label persona>[ · <task_id>]"}`; `Manual` → `{pane_id, source, clear_title: true}`; error diabaikan (stderr). Dipanggil setelah anggota `Working` di `create_team`/`spawn_senior`/`spawn_assistant` dan untuk semua anggota hidup di `set_mode`.
  - Command Tauri: `team_set_mode(session, name, mode, scope) -> Result<ModeResult, String>`, `team_pause(session, name)`, `team_resume(session, name)`, `team_auto_check(cwd: String) -> AutoCheck` (`AutoCheck { blockers: Vec<String>, targets: Vec<String>, suggested: Vec<String>, allow: Vec<String> }` — `suggested` = `auto.external`, `allow` = `auto_allow[repo]`). TS: `teamSetMode`, `teamPause`, `teamResume`, `teamAutoCheck`, tipe `ScopeKind`, `ScopeReq`, `ScopeItem`, `AutoRun`, `AutoPolicy`, `ModeResult`, `AutoCheck` (`TeamMode` dan `Team.mode` sudah ada dari 3a-2/3b); `Team` TS mendapat `paused`, `auto`, `approvals`.

- [ ] **Step 1: Verifikasi metode herdr label.** Di session herdr uji: `herdr pane report-metadata --source adinverse-studio --title "[auto] uji" <pane>` lalu cek tampilan; cari nama metode RPC (`spikes/probe.py` / sumber herdr) untuk perintah itu. Catat di `docs/spikes/2026-11-28-p3c-auto-label.md`. Bila RPC tidak ada, `apply_auto_label` memanggil CLI `herdr pane report-metadata …` lewat `herdr::binary` (path yang sama dengan GUI); tulis keputusan di file spike.
- [ ] **Step 2: Tulis test gagal** (FakeApi, tempdir repo dengan `STUDIO.md` lengkap + `ops/studio.mk`, `auto_allow {repo: ["push"]}`):
  - `set_mode_full_auto_snapshots_policy`: tim manual → `set_mode(FullAuto, Plans "a.md\nb.md")` → `team.auto.policy.allow == ["push"]`, 2 butir, setiap anggota hidup menerima pesan berisi `Mode tim sekarang Full auto`, orchestrator juga `laporan-awal.md`; `pane.report_metadata` dengan `title` diawali `[auto] ` sekali per anggota.
  - `set_mode_blocked_lists_reasons`: `STUDIO.md` tanpa `## Definisi selesai` → Err berisi `Definisi selesai`, tim tetap `Manual`, tidak ada pesan.
  - `set_mode_needs_scope`: tanpa `auto` dan `scope None` → Err `Pilih lingkup untuk mode full auto`.
  - `warnings_for_company_qa`: scope `Query`, allow `["push"]` → `warnings` memuat `Serah terima ke QA perusahaan`.
  - `create_full_auto_checks_before_herdr`: `NewTeam { mode: FullAuto, scope: None }` → Err, tidak ada `workspace.create`.
  - `pause_blocks_work_and_holds_messages`: `pause` → `spawn_assistant` Err `Tim epic-toko dijeda`; `send_message` orchestrator→senior Err `dijeda`; pesan asisten→senior yang sudah antre tidak terkirim saat penerima `Idle`; pesan Studio terkirim; `resume` → pesan antre terkirim pada `deliver_ready` berikutnya.
  - `back_to_manual_clears_label_keeps_items`: `FullAuto` → `Manual` → `report_metadata` dengan `clear_title: true`, `team.auto.items` tetap.
- [ ] **Step 3: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::`
  Expected: FAIL.
- [ ] **Step 4: Implementasi.**
- [ ] **Step 5: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 6: Commit** `feat: mode tim full auto, jeda, dan label auto`

### Task 6: `request_approval`, daftar approval, grant, `ConsumeGrant`, `report_action`

**Files:**
- Modify: `src-tauri/src/team/auto/service.rs`, `src-tauri/src/team/ops.rs`, `src-tauri/src/control/proto.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`, `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: Task 2 (`ApprovalEntry`, `GrantBook`), Task 3 (`validate_args`, `parse_make`, `command_for`), Task 4 (`append`), Task 5 (`guard_work`).
- Produces:
  - `pub const EV_APPROVALS: &str = "approvals-changed";` — payload `{approvals: [ApprovalEntry]}` semua tim hidup; dikirim setiap perubahan daftar.
  - `TeamOp::RequestApproval { target: String, summary: String, #[serde(default)] args: Vec<String> }`, `TeamOp::ReportAction { approval: String, ok: bool, note: Option<String> }`.
  - `request_approval` (urutan, teks persis): bukan anggota tim → error 3a-2; `paused` → `Ok({status:"rejected", reason:"Tim <n> dijeda"})`; `finished` → `Ok({status:"rejected", reason:"Tim <n> sudah selesai"})`; target bukan `external_targets` (dari policy bila ada, selain itu layer sekarang) → `Err("Target <t> bukan tindakan keluar terdaftar")`; `summary` kosong/ > 500 char → `Ringkasan 1 sampai 500 karakter`; `validate_args` gagal → Err-nya; Makefile tim tidak ada → blocker. Lalu: `FullAuto` dan target ∈ `policy.allow` → grant `by_user:false`, jejak `auto/diizinkan`, `Ok({status:"approved", id, command: command_for(..), expires_s: 600})`; selain itu entri `Action` (id `ap<n>`, pane/persona pemanggil), `notifier.alert("Butuh approval: <tim>", "<target>: <summary>")`, `Ok({status:"pending", id})`. Permintaan identik (pane, target, args) yang masih pending → id yang sama, tanpa notifikasi kedua.
  - `pub fn decide(self: &Arc<Self>, id: &str, approve: bool, reason: Option<String>) -> Result<(), String>` — tidak ada → `Approval <id> tidak ditemukan`; `Action`: setuju → grant `by_user:true` + pesan Studio ke pane peminta `Approval <id> untuk <target> disetujui. Jalankan sekali dalam 10 menit: <command>`; tolak → `Approval <id> untuk <target> ditolak oleh user[: <reason>].`; jejak `user/diizinkan|ditolak`. Tim `paused` dan setuju → `Err("Tim <n> dijeda; lanjutkan dulu")`. `MakefileChanged`: setuju → `policy.makefile_text` = isi sekarang, pesan ke orchestrator `Makefile tim disetujui ulang.`; tolak → hanya dibuang. `Decision`: `Err("Keputusan dijawab di pane orchestrator")`.
  - `pub fn decide_team(self: &Arc<Self>, session: &str, team: &str, approve: bool) -> Result<usize, String>` — semua entri `Action` dan `MakefileChanged` tim itu; jumlah diputuskan.
  - `pub fn approvals(&self) -> Vec<ApprovalEntry>`.
  - `Request::ConsumeGrant { holder: LeaseHolder, makefile: String, target: String, args: Vec<String> }` → `Json({ok: bool, reason?: string})`. GUI: pemanggil bukan anggota tim hidup → `{ok:false, reason:"Makefile tim hanya untuk anggota tim Studio"}`; `paused` → `Tim <n> dijeda`; makefile ≠ `policy.makefile` (atau layer sekarang bila tim manual tanpa policy) → `Makefile ini bukan Makefile tim`; isi Makefile sekarang ≠ `policy.makefile_text` → buat entri `MakefileChanged` bila belum ada pending, `{ok:false, reason:"Makefile tim berubah sejak mode dipilih; minta user menyetujui di daftar approval"}`; `consume` gagal → reason-nya; sukses → jejak `<by>/dijalankan` dengan `approval`, `{ok:true}`. Tim tanpa `auto` (Manual sejak dibuat): makefile dibandingkan dengan `layer.makefile_path()` sekarang, isi tidak dibandingkan.
  - `report_action`: `approval` bukan milik pane → `Approval <id> bukan milik pane ini`; jejak `ok|gagal` dengan `note`. Hasil `{logged:true}`.
  - Tool MCP `request_approval { target, summary, args? }` (deskripsi: `Minta izin tindakan keluar (target Makefile tim). Jawaban approved berisi perintah make persis yang boleh dijalankan sekali; pending = tunggu pesan Studio.`) dan `report_action { approval, ok, note? }`.
  - Command Tauri `approvals_list() -> Vec<ApprovalEntry>`, `approval_decide(id, approve, reason) -> Result<(), String>`, `approval_decide_team(session, team, approve) -> Result<usize, String>`; TS `approvalsList`, `approvalDecide`, `approvalDecideTeam`, `onApprovals(cb)`, tipe `ApprovalEntry`, `ApprovalKind`.

- [ ] **Step 1: Tulis test gagal**
  - `proto::every_variant_roundtrips` + `ConsumeGrant`, `TeamOp::RequestApproval`, `TeamOp::ReportAction`.
  - `auto::service::auto_allowed_is_approved_now`: full auto, allow `["push"]`, senior-fe minta `push ["BRANCH=fe-1"]` → `status approved`, `command` == `make -f <mk> push BRANCH=fe-1`; `jejak.jsonl` satu baris `auto/diizinkan`; tidak ada entri daftar.
  - `auto::service::not_allowed_goes_to_list`: `merge-release` → `pending`, `EV_APPROVALS` berisi entri, `notifier` sekali; permintaan sama lagi → id sama, `notifier` tetap sekali.
  - `auto::service::manual_never_auto`: tim Manual, target `push` di allow → `pending`.
  - `auto::service::decide_sends_command`: setuju → peminta menerima pesan berawalan `[studio from=studio persona=studio task=-] Approval ap1 untuk merge-release disetujui`; `ConsumeGrant` dengan args sama → `ok:true`; kedua kali → `ok:false`.
  - `auto::service::pause_revokes_grants`: grant aktif → `pause` → `ConsumeGrant` `ok:false` `dijeda`; `resume` → tetap `ok:false` (grant sudah dicabut); `request_approval` saat jeda → `rejected`.
  - `auto::service::makefile_change_blocks_once`: ubah isi `ops/studio.mk` → dua `ConsumeGrant` → keduanya `ok:false` `berubah`, hanya satu entri `MakefileChanged`; setujui entri → `ConsumeGrant` berikutnya `ok:true`.
  - `auto::service::wrong_target_and_args`: target `hapus` → Err `bukan tindakan keluar terdaftar`; args `MSG=a b` → Err `Nilai MSG`.
  - `auto::service::decide_team_and_decision`: dua `Action` + satu `Decision` → `decide_team(approve)` == 2; `decide(<decision>)` Err `Keputusan dijawab di pane orchestrator`.
  - `auto::service::report_action_owner_only`: pane lain → Err; pemilik → jejak `ok`.
  - `tools::tool_names_sorted` dan `mcp::stdio_initialize_and_list_tools` memuat `request_approval`, `report_action`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team:: control:: mcp::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: request_approval, daftar approval, dan grant sekali pakai`

### Task 7: Lingkup berjalan: butir, buntu, selesai, tunggu QA, pensiun senior, ringkasan harian

**Files:**
- Modify: `src-tauri/src/team/auto/service.rs`, `src-tauri/src/team/ops.rs` (`spawn_senior` + konteks), `src-tauri/src/team/lifecycle.rs` (`tick`), `src-tauri/src/team/model.rs` (`Member.context_path`), `src-tauri/src/mcp/team_tools.rs`, `src-tauri/src/mcp/tools.rs`

**Interfaces:**
- Consumes: Task 2 (`set_items`, `progress`, `final_report`), Task 4 (`day_counts`, `digest_text`), Task 6 (entri `Decision`); `TeamService::tick`, `retire` (3a-2).
- Produces:
  - `TeamOp::AutoSetItems { items: Vec<ItemReq> }` (`ItemReq { id: String, title: String }`), `TeamOp::AutoProgress { item: String, state: ItemState, note: Option<String>, commit: Option<String>, pr: Option<String>, qa: Option<String> }`, `TeamOp::RetireSenior { persona: String, summary_path: String }`.
  - `auto_set_items`/`auto_progress`: hanya orchestrator (`Hanya orchestrator yang mengatur lingkup`); tim tanpa `auto` → `Tim ini tidak punya lingkup full auto`. `Progress::BecameStuck` → entri `Decision` (`summary` = note, `item` = id) + `notifier.alert("Tim <n> butuh keputusan", "<id>: <note>")`; `LeftStuck` → entri `Decision` butir itu dibuang; `AllDone` → tulis `<results>/laporan-akhir.md` (`final_report`), `finished = true`, `notifier.alert("Tim <n> selesai", "<k> butir · laporan-akhir.md")`, pesan Studio ke orchestrator `Lingkup selesai. Laporan: <path>.` Hasil `{state, counts: {antre, kerja, nunggu_qa, selesai, buntu}}`.
  - `nunggu_qa` pertama kali (tidak ada butir lain `nunggu_qa` sebelumnya) → `last_qa_check_ms = now`.
  - `tick` tambahan (setelah logika 3a-2): untuk tim hidup `auto` tidak `finished`, tidak `paused`, ada butir `NungguQa`, `now - last_qa_check_ms >= qa_check_min * 60_000` → `send_studio(orchestrator, "Pengingat cek QA perusahaan: <id…>. Cek status di tracker, laporkan dengan auto_progress (selesai bila lolos, kerja bila dikembalikan tester).")`, `last_qa_check_ms = now`. Ringkasan harian: hari lokal sekarang ≠ `digest_day` → untuk `digest_day` lama (bila ada) hitung `day_counts` per tim (termasuk tim tertutup yang folder hasilnya masih ada) → `digest_text` → `notifier.alert`; lalu `digest_day = hari ini`.
  - `retire_senior`: hanya orchestrator; persona bukan senior hidup di tim → `<label> tidak ada di tim ini`; punya asisten hidup → `<label> masih punya asisten hidup`; `summary_path` (relatif = folder hasil tim) tidak ada → `File ringkasan tidak ditemukan: <p>`. Lalu `retire(.., RetireWhy::Accepted)` untuk pane senior, `Member.context_path = Some(path)` disimpan. `spawn_senior` untuk persona yang pernah dipensiunkan dengan `context_path` → prompt awal ditambah `\nRingkasan konteks sebelumnya: <path>`.
  - Tool MCP: `auto_set_items { items }` (deskripsi: `Orchestrator full auto: isi butir lingkup epic/query sekali saat mulai.`), `auto_progress { item, state, note?, commit?, pr?, qa? }`, `retire_senior { persona, summary_path }`.

- [ ] **Step 1: Tulis test gagal** (`start_paused`, jam uji)
  - `scope_tools_owner_and_once`: senior → Err; orchestrator `auto_set_items` dua butir → Ok; lagi → Err `sudah diambil`.
  - `stuck_creates_decision`: `buntu` + note → entri `Decision`, `notifier` sekali; `kerja` → entri hilang.
  - `all_done_finishes`: semua `selesai` → `laporan-akhir.md` ada dan memuat tabel; `finished`; `spawn_assistant` Err `sudah selesai`; `request_approval` → `rejected`.
  - `qa_reminder_every_interval`: butir `nunggu_qa` di t=0, `qa_check_min 30` → `tick` 29:59 tanpa pesan; 30:00 satu pesan `Pengingat cek QA perusahaan: epic-1`; 45:00 tanpa; 60:00 satu lagi; tim `paused` → tanpa pesan.
  - `retire_and_respawn_senior_with_context`: senior-be tanpa asisten, file `seniors/senior-be.md` → `retire_senior` Ok, pane ditutup; `spawn_senior("senior-be")` → `agent.prompt` memuat `Ringkasan konteks sebelumnya: <results>/seniors/senior-be.md`; senior dengan asisten hidup → Err.
  - `daily_digest_once`: `jejak.jsonl` dengan 3 baris `auto/dijalankan` di hari D; `digest_day = D`; `tick` di hari D+1 → `notifier` sekali `Ringkasan full auto D`; `tick` kedua di D+1 → tidak ada.
  - `restart_keeps_scope_and_pending`: `teams.json` berisi tim full auto dengan butir `nunggu_qa` (`last_qa_check_ms` 20 menit lalu) dan satu entri `Action` → `TeamService::new` → `approvals()` berisi entri; `ConsumeGrant` → `ok:false`; `tick` 10 menit kemudian → pengingat QA terkirim.
  - Daftar tool memuat `auto_set_items`, `auto_progress`, `retire_senior`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team:: mcp::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: lingkup full auto, tunggu QA, dan ringkasan harian`

### Task 8: Aturan hook tindakan keluar (`ExternalRule`)

**Files:**
- Create: `src-tauri/src/cli/hook_external.rs`
- Modify: `src-tauri/src/cli/hook_rules.rs` (`raw_segments`, `strip_prefix`), `src-tauri/src/cli/hook.rs`, `src-tauri/src/cli/mod.rs`

**Interfaces:**
- Consumes: `segments`, `matches`, `HookRule`, `Verdict`, `HookInput`, `evaluate`, `run_pre_tool_use` (3a-2 Task 12); `parse_make`, `validate_args` (Task 3); `TeamsFile`, `TEAMS_FILE`, `AutoPolicy`, `BUILTIN_EXTERNAL`; `load_layer`; `Request::ConsumeGrant` (Task 6).
- Produces:
  - `hook_rules.rs`: `pub fn raw_segments(cmd: &str) -> Vec<Vec<String>>` (tanpa membuang awalan) dan `pub fn strip_prefix(words: &[String]) -> (Vec<String>, Vec<String>)` (assignment `VAR=`, sisa); `segments` = `raw_segments` + `strip_prefix` (perilaku 3a-2 tetap).
  - `hook_external.rs`:
    - `pub const WRAPPERS: &[&str] = &["env", "sudo", "time", "nice", "command", "nohup", "timeout", "exec", "setsid", "stdbuf", "xargs"];` dan `pub const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];`
    - `pub fn expand(seg: &[String], depth: u8) -> Result<Vec<Vec<String>>, String>` — buang pembungkus beserta opsinya (`timeout <durasi>`, `stdbuf -oL`, `xargs -n1` dsb.: kata berawalan `-` dan argumen numerik/durasi pertama setelah `timeout`); shell dengan flag yang memuat `c` → `raw_segments(<string>)` diperluas rekursif; `eval <kata…>` → gabung lalu `raw_segments`; kedalaman > 3 → `Err("Perintah bersarang terlalu dalam")`.
    - `pub fn git_normalize(seg: &[String]) -> Option<Vec<String>>` — kata pertama ber-basename `git`: buang opsi global (`-C x`, `-c x`, `--git-dir[=x]`, `--work-tree[=x]`, `--namespace[=x]`, `--exec-path[=x]`, `--super-prefix[=x]`, `--config-env[=x]`, dan kata `-…` lain) → `["git", <sub>, …]`.
    - `pub fn is_git_alias_write(seg: &[String]) -> bool` — `git -c alias.*=…` atau `git config … alias.<x> …` (tanpa `--get`/`--list`/`-l`/`--get-regexp`).
    - `pub const GIT_BUILTINS: &[&str]` — subperintah git bawaan (add, am, apply, archive, bisect, blame, branch, bundle, checkout, cherry, cherry-pick, clean, clone, commit, config, describe, diff, difftool, fetch, format-patch, fsck, gc, grep, init, log, ls-files, ls-remote, ls-tree, merge, merge-base, mergetool, mv, notes, pull, push, range-diff, rebase, reflog, remote, reset, restore, rev-list, rev-parse, revert, rm, send-email, shortlog, show, show-ref, sparse-checkout, stash, status, submodule, switch, tag, worktree, cat-file, hash-object, update-index, update-ref, symbolic-ref, for-each-ref, name-rev, version, help).
    - `pub fn words_contain(cmd: &str, pattern: &str) -> bool` — teks perintah, kutip dibuang, dipecah di spasi dan `;&|()<>\`$"'`, huruf kecil; urutan kata pola muncul berurutan di mana pun.
    - `pub struct ExternalCtx { pub patterns: Vec<String>, pub full_auto: bool, pub team_member: bool, pub makefile: Option<PathBuf>, pub targets: Vec<String>, pub cwd: PathBuf, pub single_segment: bool }`
    - `pub struct ExternalRule { pub ctx: ExternalCtx }` dengan `impl HookRule` — per segmen (setelah `expand`, error expand → `Deny(<error>)` di full auto, diabaikan di Manual): (1) git: alias write → `Deny("Alias git tidak diizinkan di pane Studio")`; full auto dan subperintah ∉ `GIT_BUILTINS` → `Deny("Alias git tidak diizinkan di mode full auto: git <sub>")`; segmen ter-normalisasi cocok pola → `Deny(deny_external(pattern, targets, makefile))`. (2) cocok pola tanpa git → `Deny` sama. (3) `parse_make` = `Some` dan makefile == `ctx.makefile`: bukan anggota tim → `Deny("Makefile tim hanya untuk anggota tim Studio; minta orchestrator")`; `!single_segment` atau ada assignment awalan → `Deny("Makefile tim harus dipanggil sendirian, tanpa VAR= di depan atau perintah lain")`; `Err(e)` → `Deny(e)`; target ∉ `targets` → `Deny("Target <t> bukan tindakan keluar terdaftar")`; `validate_args` gagal → `Deny(e)`; selain itu `None` (lanjut ke pemeriksaan grant di `hook.rs`).
    - `pub fn deny_external(pattern: &str, targets: &[String], makefile: Option<&Path>) -> String` — `Perintah tindakan keluar (<pattern>) tidak boleh dijalankan langsung. Panggil request_approval {target, summary, args}, lalu jalankan perintah make yang diberikan. Target: <targets dipisah ", ">.` (+ ` Makefile tim belum diatur di STUDIO.md.` bila `None`).
  - `hook.rs` `run_pre_tool_use` (urutan baru, setelah cek `tool_name`/`HERDR_PANE_ID`/layer milik 3a-2):
    1. Baca `<data>/teams.json`: tidak ada → tidak ada tim; rusak → `team_member = true`, `full_auto = true`, policy kosong.
    2. Pane anggota tim hidup → `full_auto = team.mode == FullAuto`; patterns = `BUILTIN_EXTERNAL` ∪ layer `auto.external_patterns` ∪ `policy.patterns`; makefile/targets = policy bila ada, selain itu layer.
    3. stdin JSON tidak terbaca: `full_auto` (dari env `HERDR_SESSION`/`HERDR_PANE_ID` + `teams.json`) → tolak `Input hook tidak terbaca; perintah ditolak di mode full auto`; selain itu izinkan (3a-2).
    4. `full_auto` dan ada pola dengan `words_contain(command, pola)` sementara perintah bukan panggilan Makefile tim yang sah → tolak `deny_external`.
    5. `evaluate([&HeavyRule, &BrowserRule, &ExternalRule])` (3a-2 + aturan baru).
    6. Semua lolos dan ada panggilan Makefile tim → `Request::ConsumeGrant` (batas 2 dtk); GUI tidak menjawab → tolak `Adinverse Studio belum berjalan; Makefile tim butuh approval dari aplikasi`; `ok:false` → tolak dengan `reason`; `ok:true` → izinkan.

- [ ] **Step 1: Tulis test gagal**
  - `hook_external::disguised_patterns` (Manual, pola bawaan): `git -C . push`, `git --git-dir=.git push origin x`, `bash -c "git push origin x"`, `sh -lc 'cd a && gh pr create'`, `eval git push`, `xargs git push < f`, `FOO=1 timeout 5 gh pr create`, `nohup git push &` → `Deny` berisi `request_approval`; `git -c alias.p=push p`, `git config alias.p push` → `Deny` `Alias git`; `git push --help` → tetap `Deny` (fail-closed); `git status`, `git log --oneline` → Allow.
  - `hook_external::anywhere_only_in_auto`: `rg "git push" docs` → Allow di Manual, Deny di full auto; `git sync` (alias) → Allow Manual, Deny full auto; `bash -c "bash -c 'bash -c \"bash -c x\"'"` → Deny di full auto (`terlalu dalam`).
  - `hook_external::team_makefile_rules`: anggota tim, `make -f ops/studio.mk push BRANCH=fe-1` → `None` dari aturan (lanjut grant); `cd x && make -f ops/studio.mk push` → Deny `harus dipanggil sendirian`; `MAKEFLAGS=-e make -f ops/studio.mk push` → Deny; `make -f ops/studio.mk lint` → Deny `bukan tindakan keluar`; bukan anggota → Deny `hanya untuk anggota tim`; `make test` (Makefile lain) → Allow.
  - `hook::symlinked_makefile_needs_grant`: symlink `x.mk → ops/studio.mk`, server kontrol uji tanpa grant → deny `Tidak ada approval`.
  - `hook::grant_flow_through_gui`: server kontrol uji dengan `TeamService` dan grant untuk pane env → `("", 0)`; panggilan kedua → deny JSON.
  - `hook::no_gui_denies_team_make`: control `nope` → deny `belum berjalan`; `git status` tetap `("", 0)`.
  - `hook::bad_input_in_full_auto_denies`: stdin `{bad`, env pane anggota tim full auto → deny `Input hook tidak terbaca`; pane bukan anggota → `("", 0)`; `teams.json` rusak + stdin `{bad` → deny.
  - `hook::snapshot_patterns_survive_studio_edit`: policy snapshot berisi pola `./scripts/rilis.sh`, `STUDIO.md` sekarang tanpa pola itu → `./scripts/rilis.sh` tetap deny.
  - Test 3a-2 `bad_input_allows`, `deny_json_shape`, `lease_checked_through_gui` tetap lulus.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib cli::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: hook menolak tindakan keluar di luar Makefile tim`

### Task 9: `team_config` mode auto dan teks persona

**Files:**
- Modify: `src-tauri/src/studio/team_config.rs`, `src-tauri/src/team/service.rs` (`caller`), `src-tauri/src/studio/prompts/_common.md`, `src-tauri/src/studio/prompts/orchestrator.md`, `src-tauri/src/studio/prompts/senior-{product,designer,be,fe,qa}.md`, `src-tauri/src/studio/personas.rs` (test)

**Interfaces:**
- Consumes: Task 1, 2, 5, 6, 7; `CallerInfo`, `team_config` (3a-1 Task 10).
- Produces:
  - `CallerInfo` mendapat `#[serde(default)] pub mode: String` (`manual|fullAuto`), `#[serde(default)] pub paused: bool`, `#[serde(default)] pub auto: Option<Value>` (`{scope, source, allow, makefile, targets, qa_check_min, items_path: null}`).
  - `team_config` JSON: `team` mendapat `mode`, `paused`, `auto`; `project` mendapat `auto: {makefile, targets, suggested_allow, full_auto_blockers}`.
  - `_common.md` bagian baru `## Tindakan keluar` memuat: jangan pernah menjalankan `git push`, `gh`, skrip PR/merge/tracker secara langsung; panggil `request_approval(target, ringkasan, args)`; `approved` → jalankan persis perintah `make -f …` yang diberikan, sendirian, lalu `report_action`; `pending` → lanjut kerja lain dan tunggu pesan Studio; teks panjang lewat `BODY_FILE=<path>`; pesan "Tim dijeda" → selesaikan langkah, jangan mulai baru.
  - `orchestrator.md` bagian `## Mode full auto`: mode dari `team_config().team.mode`; Manual → tanya user untuk acc/revisi/merge; Full auto → jalan sendiri sampai lingkup habis; tulis `laporan-awal.md` berisi tafsiran `## Definisi selesai`; epic/query: ambil butir sekali lalu `auto_set_items`; laporkan setiap perubahan dengan `auto_progress`; buntu → `auto_progress(state: buntu, note: <pertanyaan>)` lalu lanjut butir lain yang tidak bergantung; setelah serah terima ke tester → `nunggu_qa`, pensiunkan senior menganggur dengan `retire_senior` (tulis ringkasan ke `seniors/<persona>.md` dulu); tiket dikembalikan tester → `kerja` di tim yang sama; plan dikerjakan berurutan.
  - Setiap senior bagian `## Mode full auto`: di full auto terima/tolak laporan asisten dan merge ke branch kerja tim tanpa bertanya; tindakan keluar tetap lewat `request_approval`; di Manual tanya orchestrator/user.

- [ ] **Step 1: Tulis test gagal**
  - `team_config::auto_fields`: caller anggota tim full auto → `team.mode == "fullAuto"`, `team.auto.allow == ["push"]`; layer tanpa makefile → `project.auto.full_auto_blockers` memuat `auto.makefile belum diisi`.
  - `personas::auto_rules_in_text`: semua persona memuat `request_approval` dan `make -f`; orchestrator memuat `auto_progress`, `auto_set_items`, `retire_senior`, `laporan-awal.md`, `nunggu_qa`; setiap senior memuat `Mode full auto`; test 3a-1 `no_client_terms` tetap lulus.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib studio::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi + tulis teks** (bahasa Indonesia, tiap file tetap ≤ 120 baris).
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama, lalu `--lib team::`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: team_config dan persona untuk mode full auto`

### Task 10: Logika frontend mode, lingkup, approval (murni)

**Files:**
- Create: `src/lib/team-auto.ts`, `src/lib/team-auto.test.ts`
- Modify: `src/lib/studio-sidebar.ts`, `src/lib/studio-sidebar.test.ts` (`autoBadge` 3b), `src/lib/team-settings.ts`, `src/lib/team-settings.test.ts`, `src/lib/api.ts` (`TeamSettings.autoAllow`)

**Interfaces:**
- Consumes: tipe TS Task 5, 6; `TeamForm` (3a-1 Task 11); `autoBadge`, `StudioGroup.auto`, `StudioRow.auto` (3b Task 4).
- Produces:
  - `studio-sidebar.ts` (perluasan fungsi 3b, tanda tangan sama, tipe hasil dipersempit): `autoBadge(t: Team): 'AUTO' | 'AUTO · jeda' | 'AUTO · selesai' | null` — `mode !== 'fullAuto'` → `null`; `auto?.finished` → `AUTO · selesai`; `paused` → `AUTO · jeda`; selain itu `AUTO`. Header grup 3b otomatis menampilkan teks ini; `StudioRow.auto` tetap `autoBadge(team) !== null`. Test 3b `auto_badge` tetap lulus.
- Produces (`team-auto.ts`):
  - `export type ScopeForm = { kind: ScopeKind; source: string; qaCheckMin: string }`; `scopeFromForm(f, teamKind): { ok: true; scope: ScopeReq } | { ok: false; error: string }` — pesan sama dengan Rust (`Lingkup wajib diisi`, `Lingkup epic hanya untuk tim epic`, `Maks 50 plan`, `Interval cek QA 5 sampai 240 menit`); epic: `source` bawaan = kunci epic.
  - `export function allowWarnings(allow: string[], kind: ScopeKind): string[]` — teks sama dengan Rust `allow_warnings`.
  - `export type ApprovalGroup = { session: string; team: string; entries: ApprovalEntry[] }`; `groupApprovals(list: ApprovalEntry[]): ApprovalGroup[]` — urut tim lalu `createdMs`.
  - `export function approvalLine(e: ApprovalEntry): string` — `Action` → `<persona> · <target> <args…> — <summary>`; `Decision` → `Butuh keputusan · <item> — <summary>`; `MakefileChanged` → `Makefile tim berubah — setujui untuk memakai isi baru`.
  - `export function itemCounts(run: AutoRun | null): Record<ItemState, number>`.
- `team-settings.ts`: `TeamForm.projects[]` mendapat `allow: string[]`; `toTeamForm`/`fromTeamForm` memetakan ke `settings.autoAllow[repo]`; `export function toggleAllow(f: TeamForm, repo: string, target: string, on: boolean): { form: TeamForm; confirm?: string }` — menyalakan `merge-release` → `confirm: 'merge-release menggabungkan ke branch rilis tanpa kamu. Izinkan?'`.

- [ ] **Step 1: Tulis test gagal**
  - `studio-sidebar.test.ts` `auto_badge_states`: manual → null; fullAuto → `AUTO`; paused → `AUTO · jeda`; finished (juga paused) → `AUTO · selesai`.
  - `scopeFromForm`: plans 51 baris → error; epic di bugfix → error; `qaCheckMin '4'` → error; epic kosong memakai kunci.
  - `allowWarnings(['push'], 'query')` memuat `Serah terima ke QA perusahaan`; `(['merge-release'], 'plans')` memuat `merge-release`.
  - `groupApprovals` dua tim, urutan stabil; `approvalLine` tiga jenis persis.
  - `team-settings.test.ts`: `toggleAllow(.., 'merge-release', true)` → `confirm` ada; roundtrip `autoAllow`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/team-auto.test.ts src/lib/team-settings.test.ts src/lib/studio-sidebar.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: logika frontend mode full auto dan approval`

### Task 11: UI minimal: daftar approval, dialog mode, palet, Pengaturan

**Files:**
- Create: `src/components/ApprovalList.svelte`, `src/components/ApprovalsDialog.svelte`, `src/components/TeamModeDialog.svelte`
- Modify: `src/components/TeamNewDialog.svelte`, `src/components/TeamSettingsForm.svelte`, `src/components/Sidebar.svelte`, `src/components/StudioRoster.svelte`, `src/lib/menus.ts`, `src/lib/menus.test.ts`, `src/lib/palette.ts`, `src/lib/palette-actions.ts`, `src/lib/palette.test.ts`, `src/App.svelte`

**Interfaces:**
- Consumes: Task 10; API Task 5, 6; `teamMenu`, `StudioRoster`, bagian "Agent butuh kamu" di `Sidebar.svelte` (3b Task 6).
- Produces:
  - `ApprovalList.svelte` props `{ entries: ApprovalEntry[]; compact?: boolean; onFocusPane: (session: string, pane: string) => void }` — per grup tim: judul tim + tombol `Setujui semua` (bila ada `Action`/`MakefileChanged`); per entri: `approvalLine`, tombol `Setujui` / `Tolak` (Action, MakefileChanged) atau `Buka pane` (Decision); tombol nonaktif + teks `Tim dijeda` bila tim `paused`; error `approvalDecide` di `role="alert"`.
  - `Sidebar.svelte`: store `approvals` (muat `approvalsList()` saat mount, berlangganan `onApprovals`); bila tidak kosong, `<ApprovalList entries={$approvals} compact onFocusPane={…jumpToAgent}>` dipasang di bagian "Agent butuh kamu" (setelah `AgentList`, sebelum `QuotaList` 3b), di mode Default dan Studio.
  - `menus.ts` `teamMenu(ctx: { collapsed: boolean; name: string; mode: TeamMode; paused: boolean })` (perluasan 3b; `mode`/`paused` dari tim): setelah `toggle` dan `sep`, item `mode` (`Mode: Full auto…` bila `manual`, `Mode: Manual` bila `fullAuto`) dan `pause` (`Jeda tim` / `Lanjutkan tim`), `sep`, lalu `closeTeam`. `StudioRoster.svelte` menangani `mode` (buka `TeamModeDialog` atau `teamSetMode(.., 'manual', null)`) dan `pause` (`teamPause`/`teamResume`), error → `toast`.
  - `ApprovalsDialog.svelte` props `{ onClose }` — memuat `approvalsList()`, berlangganan `onApprovals`, merender `ApprovalList`; kosong → `Tidak ada permintaan approval.`
  - `TeamModeDialog.svelte` props `{ team: Team; onClose }` — memanggil `teamAutoCheck(team.cwd)`; blocker → daftar alasan dan tombol `Aktifkan` nonaktif; selain itu radio lingkup (`Daftar plan` textarea satu path per baris / `Epic` (tim epic) / `Query tracker` input), `Cek QA tiap … menit` (bawaan 30), daftar `Tindakan yang jalan sendiri: <allow atau "tidak ada (semua lewat daftar approval)">`, `allowWarnings` sebagai peringatan; `Aktifkan full auto` → `teamSetMode(.., 'fullAuto', scope)`; `warnings` hasil ditampilkan sebelum tutup.
  - `TeamNewDialog`: radio `Manual` | `Full auto`; Full auto menampilkan bagian lingkup yang sama (komponen kecil bersama atau markup sama) dan blocker dari `teamAutoCheck(cwd)`; `NewTeam.mode`/`scope` dikirim.
  - `TeamSettingsForm` baris Project: kotak centang per `teamAutoCheck(repo).targets`, teks `Saran STUDIO.md: <suggested>` + tombol `Pakai saran`; `merge-release` memakai `toggleAllow` → `ConfirmDialog` dengan teks `confirm`.
  - Palet (per tim hidup di session aktif): `Approval tim (<n>)…` (global, `n` = pending) → `ApprovalsDialog`; `Mode tim <nama>: Full auto…` (tim Manual) → `TeamModeDialog`; `Mode tim <nama>: Manual` (tim full auto) → `teamSetMode(.., 'manual', null)`; `Jeda tim <nama>` / `Lanjutkan tim <nama>` → `teamPause`/`teamResume`. Notifikasi `Butuh approval` (Task 6) tidak diubah.
  - `App.svelte`: memasang `ApprovalsDialog`/`TeamModeDialog` dari aksi palet.

- [ ] **Step 1: Tulis test gagal** di `palette.test.ts`: dengan satu tim Manual `epic-toko` dan satu tim full auto `bugfix` dijeda → aksi `Mode tim epic-toko: Full auto…`, `Mode tim bugfix: Manual`, `Jeda tim epic-toko`, `Lanjutkan tim bugfix`, `Approval tim (2)…` ada; tim tertutup tidak muncul. Di `menus.test.ts` `team_menu_auto_items`: `teamMenu({collapsed:false, name:'bugfix', mode:'fullAuto', paused:true})` → id `toggle`, `sep`, `mode` (`Mode: Manual`), `pause` (`Lanjutkan tim`), `sep`, `closeTeam`; test 3b `team_menu` diperbarui dengan `mode:'manual', paused:false`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/palette.test.ts src/lib/menus.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** komponen dan aksi palet (gaya dialog yang ada: `ConfirmDialog`, `LimitsForm`).
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/palette.test.ts src/lib/menus.test.ts src/lib/team-auto.test.ts src/lib/team-settings.test.ts` lalu `herdr-shell-cli heavy -- pnpm exec vite build`
  Expected: PASS; build sukses.
- [ ] **Step 5: Commit** `feat: UI daftar approval, mode tim, dan daftar izin`

### Task 12: Dokumentasi, verifikasi penuh, uji manual

**Files:**
- Modify: `docs/mcp.md`, `CHANGELOG.md`, `docs/manual-checklist.md`

**Interfaces:**
- Consumes: semua task.

- [ ] **Step 1: Dokumentasi.** `docs/mcp.md`: tool `request_approval`, `report_action`, `auto_set_items`, `auto_progress`, `retire_senior`; kunci `STUDIO.md` `auto.makefile`, `auto.targets`, `auto.external` (saran), `auto.external_patterns`; contoh Makefile tim generik (target `push` dengan `BRANCH`, `tracker-comment` dengan `BODY_FILE`); tabel kebijakan hook (Ruling 6, 7) dan **batas jaminan** (Ruling 8, kalimat: "Hook menangkap perintah yang terlihat di teks Bash. Script atau Makefile lain yang memanggil `git push` di dalamnya tidak terlihat; batasi kredensial push di project."). `CHANGELOG.md` `[Unreleased]` → "Ditambahkan": mode tim Manual/Full auto, daftar approval, Makefile tim + hook tindakan keluar, daftar izin per project, lingkup plan/epic/query dengan tunggu QA perusahaan, Jeda, jejak dan ringkasan harian.
- [ ] **Step 2: Verifikasi penuh**
  Run: `HEAVY="herdr-shell-cli heavy --" pnpm ci:local`
  Expected: vitest PASS, cargo test PASS, `tauri build --debug --no-bundle` sukses.
- [ ] **Step 3: Uji manual** (build debug, repo uji dengan `STUDIO.md` generik: `auto: {makefile: ops/studio.mk, external_patterns: ["./scripts/rilis.sh"]}`, `## Definisi selesai`; `ops/studio.mk` target `push` yang hanya `echo push $(BRANCH) >> /tmp/uji-push.log`):
  1. Pengaturan → Tim → project: centang `push` → Simpan.
  2. Palet `Mode tim <tim>: Full auto…` → lingkup daftar plan dua file → pane tim berlabel `[auto]`.
  3. Di pane senior minta jalankan `git push` → ditolak hook dengan saran `request_approval`.
  4. Senior `request_approval push BRANCH=fe-1` → `approved`; jalankan perintahnya → baris di `/tmp/uji-push.log`; jalankan lagi → ditolak.
  5. `request_approval merge-release` → notifikasi + entri di `Approval tim (1)…`; Setujui → pesan masuk ke pane.
  6. Ubah `ops/studio.mk` → `make` ditolak + entri `Makefile tim berubah`.
  7. `Jeda tim` → `spawn_assistant` ditolak; `Lanjutkan tim`.
  8. Orchestrator `auto_progress` semua butir `selesai` → `laporan-akhir.md` + notifikasi `Tim … selesai`.
- [ ] **Step 4: Commit** `docs: mode full auto di MCP, changelog, dan checklist manual`
