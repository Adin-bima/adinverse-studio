# Adinverse Studio — Sidebar mode Studio (pemantauan tim) dan animasi pesan — Implementation Plan (3b)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Cross-plan notes:**
- Struct Rust `TeamMessageEvent` (dengan `task`, camelCase) sudah dibuat 3a-2 Task 2/8; Task 2 di sini hanya menambah tipe TS dan `onTeamMessage` (tidak mendefinisikan ulang).
- Task 1 disesuaikan dengan kode plan 2 yang ada: `Waiter` dibuat di `GateService::wait` (dipanggil `acquire`, `serve_slot`, `lease_slot`), jadi `wait`/`acquire` juga mendapat parameter `holder`; `write_holder` baru juga dipakai `reassign_lease` (3a-2 Task 1). `GateUsageView`/`usage_view`/`EV_GATE_USAGE` dan `HeavyAcquire.holder` berasal dari plan 2 Task 14/11 (masih pending — wajib selesai sebelum plan ini).
- `autoBadge` (Task 4) adalah satu-satunya definisi; plan 3c memperluasnya di `studio-sidebar.ts` (`AUTO · jeda`, `AUTO · selesai`), memasang `ApprovalList` di bagian "Agent butuh kamu", dan menambah item Jeda/mode ke `teamMenu`.

**Goal:** Sidebar yang ada mendapat toggle **Default | Studio**. Mode Studio menampilkan tim sesi aktif (orchestrator, senior, asisten menjorok) dengan status, badge, tugas, dan baris mono (slot, akun, umur), tombol "+ Tim", bagian Kuota, badge `AUTO` bila tim full auto, dan animasi titik magenta + border dashed untuk setiap pesan antar pane (fallback chip tanpa gerakan).

**Architecture:** Data datang dari tiga sumber berbasis event yang sudah ada atau disiapkan plan sebelumnya: `teams-changed` (3a-2), `gate-usage` (plan 2, diperluas di Task 1 dengan penunggu, pane pemegang, dan pool), dan view herdr (`views`). Semua penurunan baris, badge, filter, kuota, dan rencana animasi adalah fungsi murni di `src/lib/*.ts` dengan vitest; komponen `.svelte` hanya merender dan memasang timer fase animasi (tanpa loop). Mode sidebar disimpan per session di `state.json`.

**Tech Stack:** Rust (Tauri 2, serde), Svelte 5 + TypeScript, Vitest, cargo test.

**Spec:** `docs/superpowers/specs/2026-11-27-adinverse-studio-personas-design.md` — subbagian "Sidebar mode Studio (pemantauan)" (termasuk "Animasi pesan" dan fallback), plus "Mode otomatis" hanya untuk tanda `AUTO` (badge, tag per item, cincin putus-putus). Mockup yang disetujui: https://claude.ai/artifact/3NfncgZGnjyw31cqtCUCVe (`project/Main.dc.html`). **Bergantung pada:** `docs/superpowers/plans/2026-11-28-adinverse-studio-p2-gates.md` (`GateUsageView`, `gateUsage` store di `src/lib/gates.ts`, `LeaseInfo`, `LeaseHolder`, `SlotHolder`, `serve_slot`, `HeavyAcquire.holder`, `load_pools`), `.superpowers/plans-draft/2026-11-28-adinverse-studio-p3a-1-persona-foundations.md` (`TeamSettingsView`, `PersonaRow`, `teamSettingsGet`, `TeamSettingsForm.onSaved`), `.superpowers/plans-draft/2026-11-28-adinverse-studio-p3a-2-team-runtime.md` (`Team`, `Member`, `MemberState`, `TeamMode`, `EV_TEAMS`, `EV_TEAM_MESSAGE`, `teamsList`, `onTeams`, `teamClose`, dialog `TeamNewDialog` dan aksi `newTeam`). **Di luar plan ini:** mode full auto itu sendiri, menu "Jeda", daftar approval per tim, `AUTO · selesai` (plan 3c).

## Rulings

- Ruling: titik status baris Studio = `.marker` status agent herdr pane anggota (kelas sama dengan mode Default); status tim dibawa badge berwarna dengan urutan `gagal` > `butuh kamu` > `antre` > `revisi` > `review` > `mulai`, tanpa badge saat kerja/idle — spec: "struktur dan gaya sama persis"; marker sudah membawa kerja/butuh kamu/idle — biaya bila salah: warna titik beda dari mockup (hijau = kerja); cukup ubah `memberRow`.
- Ruling: "antre" = pane anggota sedang menunggu slot gate (bungkus `heavy` atau lease); Task 1 menambah `waiters` (dengan pemegang) ke `GateUsageView`, meneruskan `HeavyAcquire.holder` ke `serve_slot`, dan menulis pane sebagai baris ke-4 file holder slot — tidak ada sumber lain yang tahu pane mana menunggu atau memegang slot bungkus — biaya: CLI lama tanpa baris pane membuat slotnya tampil tanpa pemilik di baris anggota.
- Ruling: deskripsi baris = `Member.currentTask` yang diisi Studio saat pesan arah `tugas` terkirim ke anggota itu (`<id tugas> · <baris pertama ≤ 60 char>`), disimpan di `teams.json`; fallback `title` (asisten), lalu teks marker herdr — spec: "label tugas dari amplop pesan" — biaya: tugas yang isinya hanya path menampilkan path.
- Ruling: kuota pool dari `GateUsageView.pools` (`{pool, inUse, total}`); ukuran pool di-cache di `GateService` dari `pools.json` saat start dan setiap `lease_accounts`, tidak dibaca ulang setiap `pump`; kuota asisten = gate `assistant:total` — `pump` sering dipanggil, file tidak boleh dibaca di jalur panas — biaya: suntingan `pools.json` baru tampil setelah lease akun berikutnya atau restart.
- Ruling: mode disimpan di `state.json` sebagai `sidebarMode: {<session>: "studio"}` (hanya nilai `studio` yang disimpan, maks 200 entri); mode efektif Studio hanya bila tersimpan **dan** `team.json` `enabled`; toggle tidak tampil bila fitur tim mati — spec: "Mode tersimpan per session … hanya muncul kalau fitur tim aktif" — biaya: mematikan lalu menghidupkan fitur mengembalikan pilihan Studio lama (disengaja).
- Ruling: umur di baris mono hanya untuk asisten (`review` → `laporan siap · <umur sejak reportedMs>`, selain itu umur sejak `createdMs`), disegarkan oleh jam UI 60 dtk yang hanya hidup saat mode Studio tampil — "tanpa polling tambahan" di spec berlaku untuk sumber data, bukan jam tampilan — biaya: satu `setInterval` 60 dtk.
- Ruling: animasi = satu titik absolut per penerbangan di `<ul>` grup tim yang terbuka; Y awal dan akhir diukur sekali (`offsetTop + offsetHeight/2` baris `[data-pane]`) saat event tiba; gerak lewat CSS `transition: transform 500ms`; fase lewat `setTimeout` (tanpa loop rAF); maks 3 bersamaan, sisanya dilewati; tidak dianimasikan bila mode Default, grup tertutup, baris pengirim/penerima tidak tampil (filter, cari, pensiun), atau pengirim bukan anggota (`from=studio`) — spec — biaya: baris yang bergeser selama 500 ms membuat titik mendarat sedikit meleset.
- Ruling: fallback chip (`↓ <penerima>` arah `tugas`, `↑` arah `laporan`, arah `pesan` mengikuti urutan baris) dipakai bila `matchMedia('(prefers-reduced-motion: reduce)')` cocok (dibaca per event) atau `renderModeAtLaunch` = `cpu`/`no-compositing`; chip memudar 2 dtk dengan `opacity` saja, tanpa border dashed — spec — biaya: tidak ada.
- Ruling: token warna baru di `src/theme.css`: `--msg: #e879c6`, `--msg-faded: rgb(232 121 198 / 0.55)`, `--st-review: #b48ef0`; badge `revisi` = `--low`, `gagal` = `--danger`, `butuh kamu` = `--warn`, `antre`/`mulai` = `--dim` — magenta sengaja beda dari selected (biru) dan semua warna status (spec) — biaya: tidak ada.
- Ruling: mode Studio menyembunyikan `FavoritesList` dan kontrol khusus space (urut, seret, multi-pilih, ganti nama, form worktree); "Agent butuh kamu", "Sedang jalan", Pengingat, dan Antrian tetap; Kuota tepat di bawah "Agent butuh kamu" — spec dan mockup — biaya: favorit perlu satu klik toggle.
- Ruling: menu grup tim (klik kanan header) hanya `Buka grup`/`Tutup grup` dan `Tutup tim…` (konfirmasi dan `teamClose` dari 3a-2); "Jeda" dan pilihan mode menyusul di plan 3c — 3a-2 menyerahkan menu tim ke 3b — biaya: tidak ada.
- Ruling: badge `AUTO` = `autoBadge(team)` mengembalikan `'AUTO'` saat `team.mode === 'fullAuto'` (tipe TS `TeamMode = 'manual' | 'fullAuto'`), tampil di header grup dan setiap baris, titik baris diberi cincin putus-putus `--ok`; 3a-2 hanya mengenal `manual`, jadi badge belum pernah muncul sampai plan 3c — spec "Tanda agent auto" — biaya: tidak ada.
- Ruling: filter: `Butuh kamu` = pane `blocked`, `Jalan` = pane `working`, `Antre` = pane menunggu gate; senior tetap tampil bila salah satu asistennya cocok (konteks pohon), tim tanpa baris cocok disembunyikan; cari tidak peka huruf besar atas nama tim, nama baris, label persona, id tugas, dan deskripsi; cari/filter aktif membuka semua grup (sama seperti mode Default) — biaya: tidak ada.

## Global Constraints

- Semua perintah cargo/pnpm/vitest lewat `herdr-shell-cli heavy --` dengan `CARGO_BUILD_JOBS=2`, test di-scope: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::`, `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/x.test.ts`. Jangan ubah profil build Cargo. Jangan jalankan dua build Rust bersamaan.
- Pesan commit bahasa Indonesia, diakhiri baris `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Teks UI bahasa Indonesia, nada sama dengan yang ada.
- Tidak ada data klien di repo ini. Contoh generik saja: session `kerja`, tim `epic-toko`, akun `ADMIN1`, tugas `fe-1`.
- TDD: logika di `src/lib/*.ts` dengan vitest, `.svelte` tipis; setiap task satu commit.
- Berbasis event: tidak ada polling backend baru. Satu-satunya timer berulang adalah jam umur 60 dtk (Ruling umur).
- Animasi hanya CSS `transform`/`opacity`, tanpa loop JS; hormati `prefers-reduced-motion` dan mode render `cpu`/`no-compositing`.
- Komponen baru memakai token `src/theme.css` dan kelas yang ada (`.marker`, `.sr-only`, `.icon-btn`, gaya `.chip`/`.title`/`.add` di `Sidebar.svelte`); tidak ada warna hex di komponen selain lewat token.
- Kompatibel ke belakang: `state.json` lama tanpa `sidebarMode` terbaca (mode Default); file holder slot 3 baris tetap terbaca; frame `heavyAcquire` tanpa `holder` tetap jalan.

## Review Focus

1. **Sidebar mode Studio dengan tim yang anggotanya baru dibuat (pane belum ada di view herdr) atau sudah pensiun** → anggota baru tampil dengan marker `none` dan badge `mulai`, tidak crash; `Retired` tidak tampil. (Task 4: `starting_member_without_pane`, `retired_hidden`)
2. **Pesan datang beruntun (≥ 4 dalam 500 ms)** → tepat 3 titik terbang, sisanya dilewati tanpa antrean; border dashed setiap baris kembali normal setelah fasenya selesai, termasuk saat dua penerbangan menyentuh baris yang sama. (Task 7: `max_three_flights`, `marks_merge_and_clear`)
3. **Event pesan untuk session lain, grup tim tertutup, baris tersembunyi oleh cari/filter, atau `from=studio`** → tidak ada titik, tidak ada chip, tidak ada error. (Task 7: `skips_when_not_visible`)
4. **Fitur tim dimatikan saat sidebar sedang mode Studio** → sidebar langsung kembali ke Default, toggle hilang, pilihan Studio tetap tersimpan. (Task 3: `effective_mode_needs_feature`; Task 6 langkah uji manual)
5. **`pools.json` rusak atau tidak ada, gate `assistant:total` belum terdaftar** → Kuota tetap menampilkan heavy dan browser, tanpa baris asisten/pool, tanpa error. (Task 1: `broken_pools_give_empty_pool_usage`; Task 5: `quota_without_assistant_and_pools`)

---

### Task 1: Penunggu, pane pemegang, dan pool di `GateUsageView`

**Files:**
- Modify: `src-tauri/src/gate/slots.rs`, `src-tauri/src/gate/service.rs`, `src-tauri/src/gate/lease_ops.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/cli/heavy.rs`
- Modify: `src/lib/api.ts` (tipe saja)

**Interfaces:**
- Consumes: `GateService::usage_view`, `EV_GATE_USAGE`, `LeaseHolder`, `load_pools`, `serve_slot`, `HeavyAcquire.holder` (plan 2 Task 5, 8, 11, 14).
- Produces:
  - `slots::write_holder(dir, gate, n, pid, cmd, session: Option<&str>, pane: Option<&str>)`; format file `<pid>\n<cmd>\n<session>\n<pane>\n`; `Holder` mendapat `pub pane: Option<String>` (file 3 baris → `None`).
  - `SlotHolder` mendapat `pub pane: Option<String>` (dari file holder; slot lease GUI → pane pemegang lease).
  - `serve_slot(self: &Arc<Self>, gate, expect_mb, label, holder: Option<LeaseHolder>, out)`; `wait(.., holder: Option<LeaseHolder>)` dan `acquire(.., holder: Option<LeaseHolder>)` (pembuat `Waiter`; pemanggil lain, mis. antrean dan `serve_capacity`, memberi `None`); `Waiter` mendapat `pub holder: Option<LeaseHolder>`; handler `HeavyAcquire { holder, .. }` meneruskan `holder`; `lease_slot` mengisi `Some(holder)`.
  - `#[serde(rename_all = "camelCase")] pub struct WaiterView { pub gate: GateName, pub holder: Option<LeaseHolder>, pub position: u32, pub since_ms: u64 }` — hanya penunggu `Need::Slot`; `position` 1-based dalam antrean FIFO gate itu.
  - `#[serde(rename_all = "camelCase")] pub struct PoolUsage { pub pool: String, pub in_use: u32, pub total: u32 }` — urut nama pool; `in_use` dari `held_accounts()`.
  - `GateUsageView` mendapat `pub waiters: Vec<WaiterView>` dan `pub pools: Vec<PoolUsage>`; event `gate-usage` tetap hanya dikirim bila view berubah (penunggu baru/keluar ikut mengubah view).
  - `GateService` mendapat `pool_sizes: Mutex<BTreeMap<String, u32>>` dan `pub fn refresh_pools(&self)` (baca `pools.json`; error → peta kosong, catat ke stderr); dipanggil sekali di `lib.rs` setelah `GateService::new` dan di `lease_accounts` setelah `load_pools`.
  - CLI `heavy`: `record_holder` menulis pane dari `HERDR_PANE_ID` bila ada.
  - TS `api.ts`: `SlotHolder.pane: string | null`; tipe `WaiterView = { gate: string; holder: LeaseHolder | null; position: number; sinceMs: number }`, `PoolUsage = { pool: string; inUse: number; total: number }`; `GateUsageView` mendapat `waiters: WaiterView[]; pools: PoolUsage[]`.

- [ ] **Step 1: Tulis test gagal**
  - `gate::slots::holder_file_keeps_pane`: `write_holder(.., Some("kerja"), Some("w1:p2"))` → `read_holder` `pane == Some("w1:p2")`; file lama `"42\ncargo test\nkerja\n"` → `pane == None`, `session == Some("kerja")`.
  - `gate::service::waiters_listed_with_holder_and_position` (`start_paused`, pola `fx` yang ada): `heavy_slots = 1` dipegang; A menunggu dengan `holder kerja/w1:p2`, lalu B tanpa holder → `usage_view().waiters` == `[{heavy, Some(kerja/w1:p2), 1, ..}, {heavy, None, 2, ..}]`; lepas slot → A dapat, `waiters` == `[{heavy, None, 1, ..}]`.
  - `gate::service::slot_holder_reports_pane`: slot heavy dipegang lewat `serve_slot` dengan file holder ber-pane → `slot_holders()[0].pane == Some("w1:p2")`.
  - `gate::lease_ops::pool_usage_counts_accounts`: `pools.json` `{"version":1,"pools":{"admin":["ADMIN1","ADMIN2"],"bo":["BO1"]}}`, `refresh_pools`, `lease_accounts(["admin"], A)` → `usage_view().pools` == `[{admin,1,2},{bo,0,1}]`.
  - `gate::lease_ops::broken_pools_give_empty_pool_usage`: `pools.json` berisi `{` → `refresh_pools` tidak panik, `pools` kosong.
  - `cli::heavy::holder_file_has_pane_from_env`: env uji `HERDR_SESSION=kerja`, `HERDR_PANE_ID=w1:p2` (lewat fungsi env yang sudah diinjeksi di test heavy) → file holder baris ke-4 `w1:p2`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate:: cli::heavy`
  Expected: FAIL (kompilasi).
- [ ] **Step 3: Implementasi** sesuai Interfaces; `lease_slot` dan `reassign_lease` (3a-2 Task 1) memberi pane pemegang lease ke `write_holder`; pemanggil `write_holder`/`serve_slot`/`acquire` lain memberi `None`.
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate:: cli:: control::`
  Expected: PASS, termasuk test lama.
- [ ] **Step 5: Commit** `feat: penunggu, pane pemegang, dan pool di pemakaian gate`

### Task 2: Label tugas anggota dan event pesan ber-tugas

**Files:**
- Modify: `src-tauri/src/team/model.rs`, `src-tauri/src/team/ops.rs`, `src-tauri/src/team/messages.rs`
- Modify: `src/lib/api.ts`

**Interfaces:**
- Consumes: `Member`, `envelope`, `direction`, kotak keluar, `EV_TEAM_MESSAGE`, `TeamMessageEvent` (3a-2 Task 2, 8).
- Produces:
  - `Member` mendapat `#[serde(default, skip_serializing_if = "Option::is_none")] pub current_task: Option<String>` (JSON `currentTask`).
  - `pub fn task_label(task: Option<&str>, body: &str) -> String` (`model.rs`) — baris pertama tidak kosong, di-trim, dipotong 60 karakter + `…` bila lebih; dengan task → `<task> · <baris>`.
  - Saat pesan arah `tugas` benar-benar terkirim (langsung atau dari kotak keluar), penerima `current_task = Some(task_label(task, isi))`, `teams.json` disimpan, `EV_TEAMS` dikirim. Arah `laporan`/`pesan` tidak mengubahnya. `isi` = teks tanpa amplop.
  - TS `api.ts`: `Member.currentTask?: string | null`; `TeamMode = 'manual' | 'fullAuto'` dipakai di `Team.mode`; `TeamMessageEvent = { session: string; team: string; from: string; to: string; direction: 'tugas' | 'laporan' | 'pesan'; task: string | null; atMs: number }`; `onTeamMessage(cb: (e: TeamMessageEvent) => void): Promise<UnlistenFn>` (pola `onTeams`).

- [ ] **Step 1: Tulis test gagal**
  - `team::model::task_label_cuts_first_line`: `task_label(Some("fe-1"), "\n  kerjakan form validasi\nbaris dua")` == `fe-1 · kerjakan form validasi`; tanpa task → `kerjakan form validasi`; baris 70 char → 60 char + `…`.
  - `team::ops::tugas_sets_current_task`: orchestrator → senior-fe `Idle`, isi `bagi tugas toko`, task `None` → `member.current_task == Some("bagi tugas toko")`; event `team-message` berisi `"task":null` dan `"direction":"tugas"`.
  - `team::ops::queued_tugas_sets_label_on_delivery`: penerima `Working` → `current_task` belum berubah; `Idle` + `deliver_ready` → berubah.
  - `team::ops::laporan_keeps_current_task`: asisten `report_task` → `current_task` senior tidak berubah.
  - `team::model::old_teams_json_reads`: JSON anggota tanpa `currentTask` → `None`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib team::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama, lalu `--lib mcp::`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: label tugas anggota tim dari pesan tugas`

### Task 3: Mode sidebar per session

**Files:**
- Modify: `src-tauri/src/app/persist.rs`
- Create: `src/lib/studio-mode.ts`, `src/lib/studio-mode.test.ts`
- Modify: `src/lib/api.ts` (`Persisted`), `src/lib/stores.ts`

**Interfaces:**
- Produces:
  - Rust `Persisted` mendapat `#[serde(default, deserialize_with = "lenient_sidebar_mode")] pub sidebar_mode: HashMap<String, String>` (JSON `sidebarMode`): hanya nilai `"studio"` yang diterima, entri lain dilewati; `pub const MAX_SIDEBAR_MODE: usize = 200;` saat simpan dipangkas dengan urutan sesi terbuka dan favorit dulu (pola `prune_group_sort`).
  - TS `Persisted.sidebarMode: Record<string, 'studio'>`; `defaultPrefs()` `sidebarMode: {}`.
  - `studio-mode.ts`: `export type SidebarMode = 'default' | 'studio'`; `storedMode(map: Record<string, string> | undefined, session: string | null): SidebarMode`; `effectiveMode(stored: SidebarMode, featureOn: boolean): SidebarMode`; `withMode(map: Record<string, 'studio'>, session: string, mode: SidebarMode): Record<string, 'studio'>` (Default menghapus kunci, objek baru).
  - `stores.ts`: `export function setSidebarMode(session: string, mode: SidebarMode): void` → `updatePrefs({ sidebarMode: withMode(...) })`.

- [ ] **Step 1: Tulis test gagal**
  - Rust `app::persist::sidebar_mode_is_lenient_and_pruned`: `{"sidebarMode":{"kerja":"studio","lain":"x","dua":3}}` → hanya `kerja`; 250 entri dengan `openTabs ["s249"]` → setelah `save` 200 entri dan `s249` ada; `state.json` lama tanpa field → kosong.
  - Vitest `studio-mode.test.ts` (`effective_mode_needs_feature`): `storedMode({kerja:'studio'}, 'kerja')` == `studio`, sesi lain/`null` → `default`; `effectiveMode('studio', false)` == `default`, `('studio', true)` == `studio`; `withMode({kerja:'studio'}, 'kerja', 'default')` == `{}`, input tidak berubah.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `CARGO_BUILD_JOBS=2 herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib app::persist` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/studio-mode.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (dua perintah yang sama, lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/prefs.test.ts`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: mode sidebar tersimpan per session`

### Task 4: Model baris Studio (murni)

**Files:**
- Create: `src/lib/studio-sidebar.ts`, `src/lib/studio-sidebar.test.ts`

**Interfaces:**
- Consumes: `Team`, `Member`, `TeamMode` (Task 2 / 3a-2); `GateUsageView`, `LeaseInfo`, `WaiterView` (Task 1 / plan 2); `SessionView`, `AgentStatus` (`types.ts`); `statusMarker`, `Marker` (`sidebar.ts`).
- Produces:
  - `export type StudioBadge = 'gagal' | 'butuh kamu' | 'antre' | 'revisi' | 'review' | 'mulai'`
  - `export type StudioKind = 'blocked' | 'working' | 'queued' | 'other'`
  - `export type StudioRow = { pane: string; workspaceId: string; name: string; persona: string; taskId: string | null; nested: boolean; marker: Marker; badge: StudioBadge | null; desc: string; meta: string; auto: boolean; kind: StudioKind }`
  - `export type StudioGroup = { key: string; name: string; session: string; auto: string | null; rows: StudioRow[] }` — `key` = `team:<nama>` (kunci `collapsed`).
  - `export type StudioFilter = 'all' | 'blocked' | 'working' | 'queued'`; `export const STUDIO_FILTERS: { id: StudioFilter; label: string }[]` = Semua, Butuh kamu, Jalan, Antre.
  - `autoBadge(team: Team): string | null` — `'AUTO'` bila `mode === 'fullAuto'`.
  - `orderMembers(team: Team): Member[]` — tanpa `retired`; orchestrator, lalu setiap senior (urut `createdMs`) diikuti asistennya (`parent === senior.pane`, urut `createdMs`); asisten yatim di akhir.
  - `formatAge(ms: number): string` — `< 60_000` → `<1m`; `< 3_600_000` → `<n>m`; selain itu `<j>j <m>m`.
  - `metaLine(m: Member, usage: GateUsageView | null, session: string, nowMs: number): string` — bagian dipisah ` · `, urutan: gate non-`assistant:*` yang dipegang pane ini (lease slot + `holders` dengan `session`/`pane` cocok; unik, urut nama), nama akun dari lease akun pane ini (urut), `antre <gate> #<position>` per penunggu pane ini, lalu umur (asisten saja; `review` dengan `reportedMs` → `laporan siap · <umur>`, selain itu umur sejak `createdMs`).
  - `memberRow(m: Member, team: Team, view: SessionView | null, usage: GateUsageView | null, labels: Record<string, string>, nowMs: number): StudioRow` — nama: asisten → `taskId ?? labels[persona] ?? persona`, lainnya → `labels[persona] ?? persona`; marker dari `agentStatus` pane (`unknown` bila pane tidak ada di view); badge menurut urutan Ruling; `desc` = `currentTask ?? title ?? marker.text`; `kind`: `blocked` bila pane blocked, `queued` bila ada penunggu, `working` bila pane working, selain itu `other`; `nested` = role `assistant`; `auto` = `autoBadge(team) !== null`.
  - `studioGroups(teams: Team[], session: string | null, view: SessionView | null, usage: GateUsageView | null, labels: Record<string, string>, nowMs: number): StudioGroup[]` — hanya tim `session` itu dan tidak `closed`, urut `createdMs`.
  - `filterStudio(groups: StudioGroup[], query: string, f: StudioFilter): StudioGroup[]` — aturan filter/cari di Ruling.

- [ ] **Step 1: Tulis test gagal** di `studio-sidebar.test.ts`, dengan fixture tim `epic-toko` session `kerja`: orchestrator `w1:p1`, senior-fe `w1:p2`, senior-qa `w1:p3`, asisten `fe-1` (`w2:p1`, parent `w1:p2`, `working`), `fe-2` (`w3:p1`, `review`, `reportedMs = now - 12m`), `qa-1` (`w4:p1`, `retired`); label `{orchestrator:'Orchestrator','senior-fe':'Senior FE','senior-qa':'Senior QA'}`.
  - `orders_tree`: `orderMembers` → `w1:p1, w1:p2, w2:p1, w3:p1, w1:p3`.
  - `retired_hidden`: `qa-1` tidak ada di baris.
  - `badges_follow_precedence`: `failed` + pane blocked → `gagal`; pane blocked → `butuh kamu`; penunggu `heavy` → `antre`; `revision` → `revisi`; `review` → `review`; `starting` → `mulai`; `working` + pane working → `null`.
  - `starting_member_without_pane`: anggota `starting` tanpa pane di view → `marker.kind == 'none'`, badge `mulai`.
  - `meta_line_parts`: `fe-1` memegang lease `browser` slot 2, akun `{admin:'ADMIN3'}`, slot bungkus heavy (`holders` pane `w2:p1`), dibuat 6 menit lalu → `browser · heavy · ADMIN3 · 6m`; `fe-2` → `laporan siap · 12m`; senior yang menunggu `heavy` posisi 1 → `antre heavy #1` (tanpa umur); lease `assistant:fe` tidak muncul; lease pane sama di session lain tidak dihitung.
  - `desc_fallbacks`: `currentTask 'fe-1 · form'` → itu; asisten tanpa `currentTask` dengan `title` → `title`; orchestrator idle tanpa keduanya → `Agent diam`.
  - `names`: asisten → `fe-1`; senior → `Senior FE`; persona tanpa label → id persona.
  - `auto_badge`: `mode 'manual'` → `null`, `auto false`; `mode 'fullAuto'` → `'AUTO'` di grup, `auto true` di setiap baris.
  - `groups_for_session_only`: tim session `lain` dan tim `closed` tidak tampil; `key == 'team:epic-toko'`.
  - `filter_and_search`: filter `queued` dengan hanya `fe-1` menunggu → grup berisi `Senior FE` dan `fe-1`; filter `blocked` tanpa yang blocked → `[]`; cari `TOKO` → semua baris; cari `form` → baris dengan desc memuat `form` plus seniornya; cari `fe-2` → `Senior FE` + `fe-2`.
  - `format_age`: `59_999` → `<1m`; `12 * 60_000` → `12m`; `65 * 60_000` → `1j 5m`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/studio-sidebar.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** di `studio-sidebar.ts`.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: model baris sidebar mode Studio`

### Task 5: Kuota

**Files:**
- Create: `src/lib/quota.ts`, `src/lib/quota.test.ts`, `src/components/QuotaList.svelte`

**Interfaces:**
- Consumes: `GateUsageView` (Task 1).
- Produces:
  - `export type QuotaRow = { key: string; value: string; full: boolean }`
  - `quotaRows(v: GateUsageView | null): QuotaRow[]` — `null` → `[]`; baris `heavy`, `browser` (selalu bila ada di `gates`), `asisten` (dari gate `assistant:total`, hanya bila terdaftar), lalu satu baris per pool (urut nama, `key` = nama pool); `value` = `<inUse>/<slots|total>`; `full` = `inUse >= slots|total`.
  - `QuotaList.svelte` props `{ rows: QuotaRow[] }`: judul `<h2 class="title">Kuota</h2>` (gaya judul sidebar), grid dua kolom `font-family: var(--mono)` 11px, setiap sel `key` kiri dan `value` kanan, `full` → `color: var(--warn)` plus teks `sr-only` `, penuh`. Tidak merender apa pun bila `rows` kosong.

- [ ] **Step 1: Tulis test gagal** di `quota.test.ts`:
  - `quota_rows_order_and_full`: gates `heavy 2/2, browser 2/4, assistant:total 6/12, assistant:fe 3/10, docker 0/1`, pools `admin 1/10, bo 1/10` → keys `heavy, browser, asisten, admin, bo`; `heavy` full, sisanya tidak; `assistant:fe` dan `docker` tidak muncul.
  - `quota_without_assistant_and_pools`: hanya `heavy 0/2, browser 0/4`, `pools []` → dua baris.
  - `null_view`: `quotaRows(null)` == `[]`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/quota.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** `quota.ts` dan `QuotaList.svelte`.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: daftar kuota gate, asisten, dan pool akun`

### Task 6: Sidebar mode Studio (toggle, daftar tim, + Tim, menu tim)

**Files:**
- Create: `src/lib/studio-store.ts`, `src/lib/studio-store.test.ts`, `src/components/StudioRoster.svelte`, `src/components/TeamGroup.svelte`, `src/components/TeamItem.svelte`
- Modify: `src/components/Sidebar.svelte`, `src/lib/menus.ts`, `src/lib/menus.test.ts`, `src/App.svelte`, `src/components/SettingsDialog.svelte`, `src/theme.css`

**Interfaces:**
- Consumes: Task 3 (`storedMode`, `effectiveMode`, `setSidebarMode`), Task 4, Task 5; `gateUsage` store (`gates.ts`); `api.teamsList`, `api.onTeams`, `api.teamClose`, `api.teamSettingsGet` (3a-1/3a-2); `jumpToAgent` (`navigate.ts`); `collapsed`, `toggleCollapsed`, `prefs` (`stores.ts`); `openMenu`, `askConfirm`, `menuPoint` (`menu-store.ts`); handler `newTeam` Sidebar dari 3a-2 Task 5.
- Produces:
  - `studio-store.ts`: `export const teamFeature = writable(false)`; `export const personaLabels = writable<Record<string, string>>({})`; `export const teams = writable<Team[]>([])`; `export function labelsOf(v: TeamSettingsView): Record<string, string>` (`personas` id → label); `export async function refreshTeamFeature(): Promise<void>` (`teamSettingsGet` → `teamFeature`, `personaLabels`; error → `teamFeature false`); `export async function initStudio(): Promise<() => void>` (`refreshTeamFeature`, `teamsList` → `teams`, dengarkan `onTeams`; kembalikan unlisten).
  - `menus.ts`: `export function teamMenu(ctx: { collapsed: boolean; name: string }): MenuModel` — header `{ title: name }`, item `toggle` (`Buka grup`/`Tutup grup`), `sep`, `closeTeam` `Tutup tim…` (`danger: true`).
  - `TeamItem.svelte` props `{ row: StudioRow; active: boolean; msgMark: 'from' | 'to' | null; chip: string | null; onPick: (row: StudioRow) => void }`: `<li class="item" class:nested data-pane={row.pane}>` + `<button class="member">` dengan `.marker {row.marker.kind}` (cincin `outline: 1px dashed var(--ok); outline-offset: 2px` bila `row.auto`), nama (`font-weight: 500` untuk non-asisten), tag `AUTO` kecil bila `row.auto`, badge berwarna (Ruling warna), `desc` (12px `--dim`), `meta` (mono 11px `--dim`, `min-height: 14px`), `sr-only` `, <marker.text>`; padding kanan 22px (jalur animasi). `msgMark`/`chip` dipakai Task 8 (di task ini selalu `null`). Gaya hover/active meniru `.space` di `SpaceItem.svelte` (`--space-hover`, `--space-active`).
  - `TeamGroup.svelte` props `{ group: StudioGroup; collapsed: boolean; activePane: string | null; onToggle: (key: string) => void; onMenu: (g: StudioGroup, at: { x: number; y: number }) => void; onPick: (row: StudioRow) => void }`: header seperti `SpaceGroup` (chevron, nama, tag `AUTO` bila `group.auto`, meta `<n> anggota` + ` · tertutup`), `<ul class="items" style="position: relative">` berisi `TeamItem`.
  - `StudioRoster.svelte` props `{ session: string; view: SessionView | null; query: string; filter: StudioFilter; ignoreCollapse: boolean; onNewTeam: () => void; canNewTeam: boolean }`: `studioGroups` + `filterStudio` dari store; jam `now` 60 dtk (`setInterval` dibuat saat mount, dibersihkan saat destroy); daftar `<ul class="groups" aria-label="Tim">`; kosong → `Belum ada tim. Buat dengan + Tim.` (tanpa cari/filter) atau `Tidak ada tim yang cocok`; tombol `.add` `+ Tim` (ikon `PlusSignIcon`), nonaktif bila `!canNewTeam` dengan `title="Fokuskan space dulu untuk memilih folder tim"`; klik baris → `jumpToAgent({ session, workspaceId: row.workspaceId, paneId: row.pane })`; menu tim → `teamMenu`, `closeTeam` → `askConfirm` dengan teks 3a-2 (`Tutup tim <nama>? Semua pane tim ditutup, folder hasil tetap.`) → `api.teamClose(session, name)`, error → `toast(api.errorText(e))`.
  - `Sidebar.svelte`: `mode = effectiveMode(storedMode($prefs.sidebarMode, session), $teamFeature)`; saat `$teamFeature` → grup tombol `role="group" aria-label="Mode sidebar"` dengan dua tombol `aria-pressed` `Default`/`Studio` di paling atas `.scroll` (grid dua kolom, gaya mockup: latar `--bg`, tombol aktif `--tab-active`); mode Studio: placeholder/aria cari `Cari tim, persona, tugas`, judul `Tim · <session>`, chip `STUDIO_FILTERS` (state filter sendiri), `StudioRoster` menggantikan daftar space + tombol Space/Worktree + form worktree, `FavoritesList` disembunyikan, `QuotaList rows={quotaRows($gateUsage)}` tepat setelah `AgentList` "Agent butuh kamu". Mode Default tidak berubah. `onNewTeam` memanggil handler yang sama dengan item menu `newTeam` 3a-2 Task 5, dengan folder `activeSpaceCwd(view)`; `canNewTeam = activeSpaceCwd(view) !== null`.
  - `App.svelte`: `initStudio()` di `onMount`, unlisten di destroy. `SettingsDialog.svelte`: di `onSaved` milik `TeamSettingsForm` panggil `refreshTeamFeature()`.
  - `theme.css`: token `--msg`, `--msg-faded`, `--st-review` (Ruling warna).

- [ ] **Step 1: Tulis test gagal**
  - `menus.test.ts` `team_menu`: `teamMenu({collapsed:false, name:'epic-toko'})` → id `toggle` (`Tutup grup`), `sep`, `closeTeam` (`Tutup tim…`, danger); `collapsed true` → `Buka grup`.
  - `studio-store.test.ts` `labels_of`: view dengan `personas [{id:'senior-fe', label:'Senior FE', ...}]` → `{ 'senior-fe': 'Senior FE' }`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/menus.test.ts src/lib/studio-store.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces.
- [ ] **Step 4: Jalankan test dan kompilasi**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/menus.test.ts src/lib/studio-store.test.ts src/lib/sidebar.test.ts src/lib/sidebar-ui.test.ts` lalu `herdr-shell-cli heavy -- pnpm exec vite build`
  Expected: PASS; build tanpa error/peringatan a11y Svelte baru.
- [ ] **Step 5: Uji manual singkat** (`pnpm tauri dev` lewat `herdr-shell-cli heavy --`, session uji dengan satu tim dari 3a-2): fitur tim off → toggle tidak tampil; on → toggle tampil, Studio menampilkan `Tim · <session>`, grup tim bisa ditutup/dibuka (tersimpan setelah restart), klik baris memfokuskan pane, `+ Tim` membuka dialog tim baru, Kuota di bawah "Agent butuh kamu"; matikan fitur di Pengaturan saat mode Studio → sidebar kembali Default.
- [ ] **Step 6: Commit** `feat: sidebar mode Studio dengan daftar tim dan kuota`

### Task 7: Rencana animasi pesan (murni)

**Files:**
- Create: `src/lib/msg-flight.ts`, `src/lib/msg-flight.test.ts`

**Interfaces:**
- Consumes: `TeamMessageEvent` (Task 2), `SidebarMode` (Task 3).
- Produces:
  - `export const FLIGHT_MS = 500; export const LINGER_MS = 800; export const CHIP_MS = 2000; export const MAX_FLIGHTS = 3;`
  - `export type MotionMode = 'move' | 'chip'`; `motionMode(reducedMotion: boolean, renderMode: string | null): MotionMode` — `chip` bila `reducedMotion` atau `renderMode` `cpu`/`no-compositing`.
  - `export type RowPos = { y: number; index: number; name: string }` (y = tengah baris relatif `<ul>` grup).
  - `export type FlightCtx = { session: string | null; mode: SidebarMode; openTeams: Set<string>; rows: Map<string, Map<string, RowPos>>; motion: MotionMode; active: number }` — `rows`: nama tim → pane → posisi (hanya baris yang tampil).
  - `export type Flight = { id: number; team: string; from: string; to: string; motion: MotionMode; fromY: number; toY: number; arrow: '↑' | '↓'; toName: string }`.
  - `arrowFor(direction: string, fromIndex: number, toIndex: number): '↑' | '↓'` — `tugas` ↓, `laporan` ↑, lainnya ↓ bila `toIndex > fromIndex`.
  - `planFlight(ev: TeamMessageEvent, ctx: FlightCtx, nextId: number): Flight | null` — `null` bila `ev.session !== ctx.session`, `mode !== 'studio'`, tim tidak di `openTeams`, `from` atau `to` tidak ada di `rows` tim, atau `ctx.active >= MAX_FLIGHTS`.
  - `export type Phase = 'fly' | 'linger' | 'chip'`; `rowMarks(flights: { flight: Flight; phase: Phase }[]): Map<string, 'from' | 'to'>` — `fly`: pengirim `from`, penerima `to`; `linger`: penerima `to`; `chip`: tidak ada tanda; `to` menang atas `from` untuk pane yang sama.
  - `chipsOf(flights: { flight: Flight; phase: Phase }[]): Map<string, string>` — fase `chip`: pane pengirim → `<arrow> <toName>` (penerbangan terbaru menang).

- [ ] **Step 1: Tulis test gagal** di `msg-flight.test.ts` (tim `epic-toko` terbuka, baris `w1:p1` y 24 idx 0, `w1:p2` y 80 idx 1, `w2:p1` y 136 idx 2 nama `fe-1`):
  - `plans_move_flight`: event `tugas` `w1:p2` → `w2:p1` → `{fromY:80, toY:136, arrow:'↓', toName:'fe-1', motion:'move'}`.
  - `arrow_rules`: `laporan` idx 2→1 → `↑`; `pesan` 0→2 → `↓`; `pesan` 2→0 → `↑`.
  - `skips_when_not_visible`: session lain, mode `default`, tim tidak terbuka, `to` tidak di rows, `from: 'studio'` → semua `null`.
  - `max_three_flights`: `active: 3` → `null`; `active: 2` → flight.
  - `motion_mode`: `(true, 'default')` → `chip`; `(false, 'cpu')` → `chip`; `(false, 'no-compositing')` → `chip`; `(false, 'no-dmabuf')` → `move`; `(false, null)` → `move`.
  - `marks_merge_and_clear`: dua penerbangan `fly` A→B dan B→C → B `to`, A `from`, C `to`; A→B `linger` → hanya B `to`; daftar kosong → peta kosong; fase `chip` → tidak ada tanda.
  - `chips_of`: fase `chip` A→B → `{A: '↓ fe-1'}`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/msg-flight.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** di `msg-flight.ts`.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: rencana animasi pesan antar pane`

### Task 8: Animasi pesan di sidebar

**Files:**
- Modify: `src/components/StudioRoster.svelte`, `src/components/TeamGroup.svelte`, `src/components/TeamItem.svelte`

**Interfaces:**
- Consumes: Task 7 (semua ekspor), `api.onTeamMessage` (Task 2), `renderModeAtLaunch` (`stores.ts`), Task 6 komponen.
- Produces:
  - `StudioRoster`: dengarkan `onTeamMessage` saat mount; per event: kumpulkan `rows` dari DOM grup terbuka (`ul.items` per tim, `[data-pane]` → `offsetTop + offsetHeight / 2`, `index` urutan DOM, `name` dari model baris) — diukur sekali per event; `motionMode(matchMedia('(prefers-reduced-motion: reduce)').matches, $renderModeAtLaunch)`; `planFlight` dengan `active` = jumlah penerbangan hidup; simpan `{ flight, phase }` di `$state`. Fase: `move` → `fly`, `setTimeout(FLIGHT_MS)` → `linger`, `setTimeout(LINGER_MS)` → hapus; `chip` → `chip`, `setTimeout(CHIP_MS)` → hapus. Semua timer dibersihkan saat destroy. Teruskan `rowMarks` dan `chipsOf` ke grup, dan penerbangan `move` per tim.
  - `TeamGroup` props tambahan `{ flights: Flight[]; marks: Map<string, 'from' | 'to'>; chips: Map<string, string> }`: satu `<span class="msg-dot" aria-hidden="true">` per penerbangan fase `fly` di `ul.items`: `position: absolute; right: 6px; top: 0; width: 9px; height: 9px; margin-top: -4px; border-radius: 50%; background: var(--msg); box-shadow: 0 0 0 3px var(--msg-faded); pointer-events: none; z-index: 2`; dipasang dengan `transform: translateY(fromY px)`, lalu pada frame berikut (satu `requestAnimationFrame`, bukan loop) di-set `translateY(toY px)` dengan `transition: transform 500ms cubic-bezier(0.4, 0, 0.2, 1)`.
  - `TeamItem`: `msgMark 'from'` → `outline: 1.5px dashed var(--msg-faded); outline-offset: -3px`; `'to'` → `outline: 1.5px dashed var(--msg)`; tanpa transisi outline. `chip` → `<span class="msg-chip">` mono 11px `color: var(--msg)` di baris nama, `animation: msg-chip-fade 2s forwards` (opacity 1 → 0); `sr-only` tidak dipakai (pesan sudah diumumkan oleh status herdr). `@media (prefers-reduced-motion: reduce)` membuat `.msg-dot` `display: none` sebagai pengaman kedua.

- [ ] **Step 1: Tambah test logika yang dipakai komponen** di `msg-flight.test.ts`: `rows_from_layout` untuk fungsi murni baru `rowsFromLayout(items: { pane: string; top: number; height: number; name: string }[]): Map<string, RowPos>` (`top 0, height 56` → `y 28`, `index` sesuai urutan); komponen memanggilnya dengan data `offsetTop`/`offsetHeight`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/msg-flight.test.ts`
  Expected: FAIL (`rowsFromLayout` belum ada).
- [ ] **Step 3: Implementasi** `rowsFromLayout` dan komponen.
- [ ] **Step 4: Jalankan test dan kompilasi**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/msg-flight.test.ts src/lib/studio-sidebar.test.ts` lalu `herdr-shell-cli heavy -- pnpm exec vite build`
  Expected: PASS; build sukses.
- [ ] **Step 5: Uji manual** (build dev, tim uji 3a-2): orchestrator mengirim tugas ke Senior FE → titik magenta turun di tepi kanan dari baris orchestrator ke Senior FE ±500 ms, pengirim border dashed pudar, penerima dashed penuh dan tetap ±800 ms setelah titik sampai; laporan asisten → titik naik; lima pesan cepat → paling banyak 3 titik; grup ditutup → tidak ada animasi; OS "reduce motion" aktif (atau mode render `Render CPU`) → chip `↓ Senior FE` di baris pengirim memudar ±2 dtk tanpa titik. Catat hasil di `docs/manual-checklist.md` (Task 9).
- [ ] **Step 6: Commit** `feat: animasi pesan antar pane di sidebar Studio`

### Task 9: Dokumentasi, verifikasi penuh

**Files:**
- Modify: `CHANGELOG.md`, `docs/manual-checklist.md`

**Interfaces:**
- Consumes: semua task sebelumnya.

- [ ] **Step 1: Dokumentasi.** `CHANGELOG.md` `[Unreleased]` → "Ditambahkan": toggle sidebar Default/Studio (tersimpan per session, hanya saat fitur tim aktif), daftar tim dengan status/badge/tugas/slot/akun/umur, `+ Tim` dan menu tutup tim, bagian Kuota (heavy, browser, asisten, pool akun), animasi pesan antar pane dengan fallback tanpa gerakan. `docs/manual-checklist.md`: bagian "Sidebar mode Studio" berisi langkah uji manual Task 6 Step 5 dan Task 8 Step 5, plus: pane menunggu `heavy` tampil `antre` dengan meta `antre heavy #1`; asisten melapor → badge `review` dan meta `laporan siap · <umur>`; asisten pensiun → hilang dari daftar; slot `heavy` penuh → baris Kuota `heavy` berwarna peringatan.
- [ ] **Step 2: Verifikasi penuh**
  Run: `HEAVY="herdr-shell-cli heavy --" pnpm ci:local`
  Expected: vitest PASS, cargo test PASS, `tauri build --debug --no-bundle` sukses.
- [ ] **Step 3: Commit** `docs: sidebar mode Studio di changelog dan checklist manual`
