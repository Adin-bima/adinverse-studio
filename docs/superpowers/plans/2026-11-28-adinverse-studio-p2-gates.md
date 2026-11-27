# Adinverse Studio — Gate Bernama, Lease, dan Pool Akun — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Gate `heavy` yang ada menjadi gate bernama (`heavy`, `browser`, `assistant:<bidang>`, gate project), slot bisa dipegang lintas perintah lewat lease yang dipegang pane, akun uji dipinjam dari pool tanpa berpasangan, dan kuota tampil di status bar serta panel antrean.

**Architecture:** Nama gate jadi tipe sendiri (`GateName`). Aturan `decide`, file kunci slot, dan buku slot di `GateService` dibuat per gate; `heavy` tetap memakai file `heavy.slot<n>.lock` yang sama. Lease lintas perintah hidup di GUI: `GateService` memegang `SlotGuard` dan file kunci slot selama lease hidup, dicatat di `LeaseBook` (murni, tanpa I/O) dengan pemegang = pane herdr (`session` + `pane`). Lease lepas saat dilepas pemiliknya, saat pane hilang dari view session yang terattach, atau 15 menit tanpa pemakaian. Agent memakai lease lewat MCP dan CLI melalui permintaan kontrol baru; GUI mengirim event `gate-usage` untuk status bar dan panel antrean.

**Tech Stack:** Rust (Tauri 2, tokio, serde, clap, fs file locks), Svelte 5 + TypeScript, Vitest, cargo test.

**Spec:** `docs/superpowers/specs/2026-11-27-adinverse-studio-personas-design.md` — "Bagian 2 — Gate bernama dan peminjaman", plus "Keputusan setelah review builder" no. 1, 2, 4, 8 dan "Diserahkan ke builder" (mekanisme lock lease).

## Rulings

- Ruling: pemegang lease = `LeaseHolder { session, pane }` dari env pane pemanggil (`HERDR_SESSION`, `HERDR_PANE_ID`), bukan argumen tool — id pane herdr hanya unik per session, dan argumen bisa dipalsukan — biaya bila salah: script di luar pane herdr tidak bisa meminjam; tambah flag `--holder` di CLI belakangan.
- Ruling: lease (slot dan akun) dipegang proses GUI; GUI mengunci file `<gate>.slot<n>.lock` selama lease hidup. Tanpa GUI, tool lease menjawab error, tidak ada fallback lokal — hanya GUI yang hidup lama dan memantau pane — biaya: tanpa app terbuka, gate `browser` tidak bisa dipakai (bungkus `heavy --gate browser` tetap jalan lokal).
- Ruling: lease tidak disimpan ke disk; GUI restart melepas semua lease, dan `renew_lease` untuk id yang tidak dikenal menjawab error supaya agent meminjam ulang — sederhana dan tidak ada lease hantu — biaya: setelah restart GUI, slot bisa terpakai lebih dari batas sampai agent lama melepas.
- Ruling: pane tertutup dideteksi untuk session yang terattach di GUI (daftar pane registry, dicek setiap sampel memori, grace 30 detik setelah lease dibuat); session yang tidak terattach mengandalkan batas umur 15 menit — tidak menambah polling `session.snapshot` — biaya: slot milik pane yang ditutup di session lain tertahan sampai 15 menit.
- Ruling: setiap pemakaian gate oleh pemegang (bungkus `heavy`, `acquire_slot`, `lease_account`, `renew_lease`) memperpanjang semua lease pemegang itu 15 menit — sesuai keputusan review no. 2 — biaya: pane yang terus menjalankan `heavy` tidak pernah kehilangan lease browser yang lupa dilepas.
- Ruling: definisi pool sementara dibaca dari `pools.json` di folder data app (`{"version":1,"pools":{"admin":["ADMIN1",...]}}`); `STUDIO.md` (plan 4) nanti menjadi sumber kedua lewat fungsi yang sama — lapisan project belum ada — biaya: format `pools.json` perlu migrasi bila plan 4 memilih bentuk lain.
- Ruling: `lease_account` semua-atau-tidak-sama-sekali lintas pool yang diminta, dan satu pane hanya memegang satu akun per pool — mencegah deadlock pegang-sebagian dan bocor karena retry — biaya: asisten yang butuh dua akun dari pool yang sama harus dari dua pane.
- Ruling: gate `assistant:<bidang>` sudah valid (nama, file kunci, slot di `gateSlots`), tapi tidak bisa diambil lewat MCP, CLI `lease`, atau `heavy --gate`; `release_by_holder` dari agent tidak melepasnya. API internal `GateService` menerimanya untuk `spawn_assistant` di plan 3a — Studio yang memegang slot asisten (keputusan review no. 4) — biaya: plan 3a harus memanggil API internal, bukan tool MCP.
- Ruling: slot `browser` 1–8 (bawaan 4) di `limits.json` dan form Batas; gate lain lewat `gateSlots` (0–10, bawaan 1 bila tidak tercantum), tanpa UI di plan ini — Pengaturan "Tim" ada di plan 3 — biaya: gate project hanya bisa diatur dengan menyunting `limits.json`.
- Ruling: aturan level memori (slot pertama di OK/TIGHT, berikutnya hanya OK) berlaku untuk semua gate termasuk `browser` dan `assistant:*` — bunyi spec — biaya: browser tertahan di TIGHT padahal ringan; ubah di `decide` bila terbukti mengganggu.
- Ruling: dialog "Batas tercapai" hanya untuk penunggu tanpa batas waktu (bungkus perintah, semua gate); `acquire_slot` dan `lease_account` punya batas waktu (bawaan 120 dtk, maks 600) dan menjawab `{granted:false, reason}` — agent bisa memutuskan sendiri, user tidak dibanjiri dialog — biaya: browser yang tertahan memori tidak bisa di-"Lanjut sekali ini".
- Ruling: id lease berprefiks jenis (`s<n>` slot, `a<n>` akun); `release_slot` menolak id `a…` dan `release_account` menolak id `s…` — kesalahan agent terlihat jelas — biaya: tidak ada.
- Ruling: command Tauri `heavy_slots` diganti `gate_usage` (semua gate + lease) — satu sumber untuk status bar dan panel — biaya: tidak ada pemakai lain.

## Global Constraints

- Semua perintah cargo/pnpm/vitest lewat `herdr-shell-cli heavy --` dengan `CARGO_BUILD_JOBS=2`, test di-scope: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::`, `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/x.test.ts`. Jangan ubah profil build Cargo. Jangan jalankan dua build Rust bersamaan.
- Pesan commit bahasa Indonesia, diakhiri baris `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Teks UI dan pesan error bahasa Indonesia, nada sama dengan yang ada.
- Tidak ada data klien di repo ini (nama perusahaan, kunci tiket, nama orang). Contoh akun selalu generik (`ADMIN1`, `BO1`).
- TDD; setiap task satu commit yang bisa direview sendiri.
- Kompatibel ke belakang: `adinverse-studio-cli heavy [--expect N] -- <cmd>` tanpa `--gate` tetap memakai gate `heavy` dengan file `heavy.slot<n>.lock` yang sama; frame kontrol `heavyAcquire` lama (tanpa `gate`/`holder`) tetap diterima.
- Nama gate: `heavy` (bawaan 2 slot), `browser` (bawaan 4 slot), `assistant:<bidang>`, gate project. Umur lease 15 menit (`LEASE_TTL_MS = 900_000`).
- Pemegang lease = pane id (bersama session-nya). Lease lepas saat dilepas, saat pane ditutup, atau saat umur habis.
- Akun antar pool tidak berpasangan. Satu akun hanya dipegang satu pemegang. Aplikasi tidak pernah membaca kredensial, hanya nama akun.
- Tetap event-driven: tidak ada loop polling baru; pengecekan umur lease dan pane hilang menumpang loop sampel memori yang ada di `GateService::spawn_watch`.

## Review Focus

1. **Agent lupa melepas lease browser lalu diam** → slot kembali bebas tepat setelah 15 menit tanpa pemakaian, penunggu berikutnya langsung dapat. (Task 9: `lease_expires_after_ttl_and_next_waiter_gets_slot`)
2. **Pane ditutup saat memegang slot dan akun** → keduanya lepas dalam satu sampel setelah pane hilang dari view; lease yang baru dibuat (< 30 dtk) tidak ikut lepas hanya karena view belum memuat pane-nya. (Task 10)
3. **GUI restart saat lease dipegang** → file kunci bebas, `renew_lease` menjawab `lease s3 tidak dikenal`, agent bisa meminjam ulang. (Task 9: `renew_unknown_lease_is_error`)
4. **CLI atau frame lama tanpa `--gate`** → tetap gate `heavy`, file `heavy.slot<n>.lock`, teks tunggu sama persis (`slot heavy penuh (2/2)`). (Task 4, Task 6)
5. **Dua pane meminta pool yang tinggal satu akun bersamaan** → tepat satu dapat, yang lain menunggu lalu dapat akun itu setelah dilepas; tidak ada akun yang dipegang dua pane. (Task 9: `last_account_goes_to_one_waiter_then_the_next`)

---

### Task 1: Tipe nama gate

**Files:**
- Create: `src-tauri/src/gate/names.rs`
- Modify: `src-tauri/src/gate/mod.rs` (`pub mod names; pub use names::GateName;`)

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)] #[serde(try_from = "String", into = "String")] pub struct GateName(String);`
  - `GateName::parse(s: &str) -> Result<GateName, String>`; `GateName::heavy()`, `GateName::browser()`; `GateName::assistant(field: &str) -> Result<GateName, String>`; `as_str(&self) -> &str`; `is_assistant(&self) -> bool`; `file_stem(&self) -> String`; `impl Display`.
  - `pub const HEAVY: &str = "heavy"; pub const BROWSER: &str = "browser"; pub const ASSISTANT_PREFIX: &str = "assistant:";`

Aturan nama: gate biasa `^[a-z][a-z0-9-]{0,23}$` dan tidak diawali `assistant`; gate asisten `assistant:` + bidang dengan pola yang sama. Error: `nama gate tidak valid: <s> (huruf kecil, angka, '-')`. `file_stem` mengganti `:` dengan `-` (`assistant:fe` → `assistant-fe`).

- [ ] **Step 1: Tulis test gagal** di `names.rs`:
  - `parses_builtin_and_project_names`: `heavy`, `browser`, `docker`, `e2e-db` valid; `as_str` sama dengan input.
  - `assistant_names`: `GateName::parse("assistant:fe")` valid, `is_assistant()` true, `file_stem()` == `"assistant-fe"`; `GateName::assistant("qa").unwrap().as_str()` == `"assistant:qa"`.
  - `rejects_bad_names`: `""`, `"Heavy"`, `"1x"`, `"a b"`, `"heavy.slot"`, `"assistant"`, `"assistant-fe"`, `"assistant:"`, `"assistant:FE"`, 25 huruf → `Err` berisi `nama gate tidak valid`.
  - `serde_roundtrip_and_reject`: `serde_json::to_string(&GateName::browser())` == `"\"browser\""`; `from_str::<GateName>("\"x y\"")` Err.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::names`
  Expected: FAIL (modul belum ada).
- [ ] **Step 3: Implementasi** di `names.rs` (validasi dengan iterasi char, tanpa crate regex baru).
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: 4 passed.
- [ ] **Step 5: Commit** `feat: tipe nama gate`

### Task 2: Slot per gate di batas (`limits.json`) dan form Batas

**Files:**
- Modify: `src-tauri/src/memory/limits.rs`
- Modify: `src/lib/limits.ts`, `src/lib/limits.test.ts`, `src/components/LimitsForm.svelte`

**Interfaces:**
- Consumes: `GateName` (Task 1).
- Produces:
  - `Limits` mendapat `pub browser_slots: u8` (bawaan 4, JSON `browserSlots`) dan `pub gate_slots: BTreeMap<String, u8>` (bawaan kosong, JSON `gateSlots`). Keduanya punya default serde, jadi `limits.json` lama tetap terbaca.
  - `pub const DEFAULT_GATE_SLOTS: u8 = 1;` `pub fn slots_for(&self, g: &GateName) -> u8`: `heavy` → `heavy_slots`, `browser` → `browser_slots`, lainnya → `gate_slots.get(g)` atau `DEFAULT_GATE_SLOTS`.
  - Validasi tambahan: `browser_slots` 1..=8 (`Slot browser harus 1 sampai 8`); kunci `gate_slots` lolos `GateName::parse` dan bukan `heavy`/`browser` (`Gate <k> tidak valid di gateSlots`); nilai 0..=10 (`Slot gate <k> harus 0 sampai 10`).
  - TS: `Limits` mendapat `browserSlots: number; gateSlots: Record<string, number>`; `LimitsForm` mendapat `browserSlots: string`; `fromLimitsForm` memvalidasi 1–8 dengan pesan yang sama.

- [ ] **Step 1: Tulis test gagal**
  - Rust `old_file_gets_gate_defaults`: `limits.json` versi lama (tanpa dua field baru) → `browser_slots == 4`, `gate_slots` kosong, field lain dari file.
  - Rust `slots_for_each_gate`: default → heavy 2, browser 4, `docker` 1, `assistant:fe` 1; `gate_slots = {"assistant:fe": 10, "docker": 0}` → 10 dan 0.
  - Rust `gate_slot_bounds`: `browser_slots` 0 dan 9 Err; `gateSlots {"docker": 11}` Err; `{"heavy": 1}` Err; `{"Bad": 1}` Err; `{"docker": 0}` Ok.
  - Vitest di `limits.test.ts`: `toLimitsForm` membawa `browserSlots: '4'`; `fromLimitsForm` dengan `browserSlots: '9'` → `{ok:false, error:'Slot browser harus 1 sampai 8'}`; hasil sukses mempertahankan `gateSlots` dari `base`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib memory::limits` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/limits.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** field, validasi, `slots_for`; form Batas mendapat baris `<label><span>Slot browser</span>…` tepat di bawah "Slot heavy".
- [ ] **Step 4: Jalankan test, pastikan lulus** (dua perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: jumlah slot per gate di pengaturan batas`

### Task 3: File kunci slot per gate

**Files:**
- Modify: `src-tauri/src/gate/slots.rs`
- Modify (pemanggil, mekanis): `src-tauri/src/gate/service.rs`, `src-tauri/src/cli/heavy.rs`, `src-tauri/src/control/tests.rs`

**Interfaces:**
- Consumes: `GateName::file_stem`.
- Produces: semua fungsi publik di `slots.rs` mendapat parameter `gate: &GateName` setelah `dir`: `slot_path`, `try_lock_slot`, `holder_path`, `write_holder`, `read_holder`, `describe_holder`, `holders_suffix`, `existing_slots`, `candidates`, `is_held`, `held_slots`. Nama file `<stem>.slot<n>.lock` dan `<stem>.slot<n>.holder`; untuk `heavy` tetap `heavy.slot<n>.lock`. File sementara holder `<stem>.slot<n>.holder.<pid>.tmp`.

- [ ] **Step 1: Ubah test yang ada ke tanda tangan baru** (pakai `GateName::heavy()`), lalu tambah:
  - `gates_have_separate_files`: kunci `browser` slot 1 → `slot_path` berakhir `browser.slot1.lock`; `existing_slots(dir, &heavy)` kosong, `existing_slots(dir, &browser)` == `{1}`; `is_held(dir, &heavy, 1)` false.
  - `assistant_gate_file_name`: `slot_path(dir, &GateName::parse("assistant:fe")?, 2)` berakhir `assistant-fe.slot2.lock`; file `assistant-fe.slot2.lock` tidak terhitung untuk gate biasa bernama lain.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::slots`
  Expected: FAIL (kompilasi).
- [ ] **Step 3: Implementasi**; semua pemanggil yang ada memberi `&GateName::heavy()` (perilaku tidak berubah).
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate:: cli:: control::`
  Expected: PASS, termasuk test heavy dan control yang ada.
- [ ] **Step 5: Commit** `refactor: file kunci slot per gate`

### Task 4: Aturan `decide` per gate

**Files:**
- Modify: `src-tauri/src/gate/rules.rs`, `src-tauri/src/gate/mod.rs`
- Modify (pemanggil): `src-tauri/src/gate/service.rs`, `src-tauri/src/cli/heavy.rs`, `src-tauri/src/mcp/tools.rs`, `src-tauri/src/queue/scheduler.rs` (bila memakai `GateState`)

**Interfaces:**
- Consumes: `GateName`, `Limits::slots_for`.
- Produces:
  - `Need::Slot { gate: GateName, expect_mb: Option<u64> }` menggantikan `Need::Heavy { expect_mb }`.
  - `GateState { pub in_use: BTreeMap<GateName, u8>, queue_active, last_launch_ms, paused }` menggantikan `heavy_in_use`; `GateState::in_use_of(&self, g: &GateName) -> u8` (0 bila tidak ada); `GateState::default()` (semua nol, tidak dijeda).
  - `HoldReason::Slots { gate: GateName, in_use: u8 }`; `reason_text` → `slot {gate} penuh ({n}/{n})`.
  - `decide`: jumlah slot = `l.slots_for(gate)`; slot pertama di OK/TIGHT, berikutnya hanya OK; `expect_mb` + `heavy_margin_mb` berlaku untuk semua gate. `swap_info` memperlakukan `Need::Slot` seperti `Heavy` dulu.

- [ ] **Step 1: Ubah test yang ada** (`heavy(e)` jadi `Need::Slot { gate: GateName::heavy(), expect_mb: e }`, `gs(heavy, q)` mengisi `in_use[heavy]`). Teks `slot heavy penuh (2/2)` di `reason_text_indonesian` tidak berubah. Tambah:
  - `browser_counts_its_own_slots`: `in_use = {heavy: 2}` → `Slot{browser}` di 9000 MB Allow slot 1; `in_use = {browser: 4}` → Hold `Slots { gate: browser, in_use: 4 }`, teks `slot browser penuh (4/4)`.
  - `zero_slot_gate_always_holds`: `gate_slots = {"docker": 0}` → Hold `Slots`, juga di 20000 MB.
  - `level_rule_applies_to_every_gate`: browser dengan `in_use {browser:1}` di 7000 MB (TIGHT) → Hold `Level(Tight)`; di 9000 MB → Allow slot 2.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::rules`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** di `rules.rs`; pemanggil lain memakai `Need::Slot { gate: GateName::heavy(), .. }` dan `GateState::default()`. `GateService` sementara hanya mengisi `in_use[heavy]` (Task 5 mengisi semua gate).
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: aturan gate per nama gate`

### Task 5: `GateService` dengan buku slot per gate

**Files:**
- Modify: `src-tauri/src/gate/service.rs`, `src-tauri/src/gate/mod.rs`, `src-tauri/src/control/handler.rs`

**Interfaces:**
- Consumes: Task 3, Task 4.
- Produces:
  - `slots: Mutex<BTreeMap<GateName, SlotBook>>` (urutan kunci tetap: `state`, `waiters`, `slots`).
  - `SlotGuard { svc, pub gate: Option<GateName>, pub slot: Option<u8> }`; drop memanggil `release_slot_number(gate, n)`.
  - `pub async fn serve_slot(self: &Arc<Self>, gate: GateName, expect_mb: Option<u64>, label: String, out: ReplySink)` menggantikan `serve_heavy` (handler memanggilnya dengan `GateName::heavy()` sampai Task 6).
  - `Waiter` mendapat `deadline: bool`; `dialog_worthy(need, reason, waited_ms, has_deadline)`: penunggu dengan batas waktu tidak pernah membuka dialog; `Slots` membuka dialog setelah `SLOT_ASK_AFTER_MS` untuk semua gate.
  - `pub fn known_gates(&self) -> BTreeSet<GateName>`: `heavy`, `browser`, kunci `gate_slots`, dan setiap gate yang punya buku/penunggu.
  - `refresh_external` memeriksa file kunci setiap `known_gates()`.
  - `SlotHolder` mendapat `pub gate: GateName`; `slot_holders()` mengembalikan semua gate, urut gate lalu slot.
  - `#[derive(Serialize, Clone, PartialEq, Debug)] #[serde(rename_all = "camelCase")] pub struct GateUsage { pub gate: GateName, pub in_use: u8, pub slots: u8 }` dan `pub fn usage(&self) -> Vec<GateUsage>` untuk `known_gates()`.
  - `pump`: kepala antrean FIFO per gate (`BTreeMap<GateName, HoldReason>`), jadi penunggu `heavy` tidak menahan penunggu `browser`.

- [ ] **Step 1: Tulis test gagal** (di modul test `service.rs`, pola `fx`/`ReplySink::test_pair` yang ada):
  - `heavy_head_does_not_block_browser`: 2 slot heavy dipegang + 1 penunggu heavy, lalu minta `browser` → langsung `Granted` slot 1, penunggu heavy tetap menunggu.
  - `browser_slots_full_then_freed`: `browser_slots = 1`; guard A dipegang, B menunggu dengan `Waiting { reason: "slot browser penuh (1/1)…" }` (awalan), drop A → B dapat slot 1.
  - `external_browser_lock_is_counted`: kunci `browser.slot1.lock` dari luar (`try_lock_slot`) dengan `browser_slots = 1` → `usage()` berisi `GateUsage { gate: browser, in_use: 1, slots: 1 }` setelah `refresh_external`, penunggu browser tertahan.
  - `usage_lists_builtin_gates`: layanan baru → `usage()` == `[browser 0/4, heavy 0/2]`.
  - `deadline_waiter_never_asks`: penunggu `browser` dengan deadline di memori CRITICAL → tidak ada event `limit-reached`; tanpa deadline (heavy) tetap ada.
  - Test yang ada (`slot_released_when_guard_dropped`, `fifo_head_blocks_later_heavy_waiters`, `restarted_gui_counts_slot_files_held_by_running_clis`, dst.) tetap lulus tanpa diubah selain tanda tangan.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::service`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces. `waiter_status` menambahkan `holders_suffix` untuk gate penunggu itu saja.
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate:: control:: queue::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: layanan gate memegang slot per gate`

### Task 6: `heavy --gate` di CLI dan protokol kontrol

**Files:**
- Modify: `src-tauri/src/control/proto.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/cli/args.rs`, `src-tauri/src/cli/heavy.rs`, `src-tauri/src/cli/mod.rs`

**Interfaces:**
- Consumes: Task 5 `serve_slot`.
- Produces:
  - `Request::HeavyAcquire { expect_mb, label, #[serde(default, skip_serializing_if = "Option::is_none")] gate: Option<GateName> }`; `None` = `heavy`.
  - `HeavyArgs` mendapat `#[arg(long, default_value = "heavy")] pub gate: String` (bantuan: `Gate: heavy, browser, atau gate project`).
  - `run_heavy_with` mem-parse gate dulu: nama tidak valid → stderr `[adinverse-studio heavy] <pesan GateName>` exit 2; gate `assistant:*` → `[adinverse-studio heavy] slot asisten diatur Adinverse Studio, tidak bisa lewat heavy` exit 2. Gate dipakai di permintaan GUI, kunci slot, `record_holder`, dan `local_acquire` (jumlah slot `limits.slots_for(&gate)`).
  - Teks pemakaian: `Pakai: adinverse-studio heavy [--gate <nama>] [--expect <MB>] -- <perintah…>`.

- [ ] **Step 1: Tulis test gagal**
  - `proto::wire_format_is_tagged_camel_case`: frame lama `{"cmd":"heavyAcquire","expectMb":10,"label":"x"}` tetap hasil serialisasi untuk `gate: None`, dan bisa di-parse; `gate: Some(browser)` → `…,"gate":"browser"}`.
  - `args::remind_and_heavy_parse`: tanpa `--gate` → `h.gate == "heavy"`; `heavy --gate browser -- npx playwright test` → `"browser"`.
  - `heavy::local_gate_uses_the_named_gate_files`: tanpa GUI, `browser_slots = 1` di `limits.json`, `browser.slot1.lock` dipegang test → perintah menunggu; `heavy.slot1.lock` tetap bebas; lepas kunci → perintah jalan dan exit 0.
  - `heavy::gui_lease_on_browser_gate`: varian `gui_lease_is_held_while_the_command_runs` dengan `--gate browser` → `gate.usage()` browser `in_use == 1` selama jalan, `browser.slot1.lock` dipegang.
  - `heavy::assistant_gate_rejected`: `--gate assistant:fe` → exit 2 tanpa menjalankan perintah.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib cli:: control::proto`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.** Handler: `HeavyAcquire { gate, .. }` → `serve_slot(gate.unwrap_or_else(GateName::heavy), …)`.
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama, lalu `--lib gate::`). Expected: PASS.
- [ ] **Step 5: Commit** `feat: opsi --gate untuk heavy`

### Task 7: Buku lease (murni)

**Files:**
- Create: `src-tauri/src/gate/lease.rs`
- Modify: `src-tauri/src/gate/mod.rs`

**Interfaces:**
- Consumes: `GateName`, `crate::reminders::store::Origin`.
- Produces:
  - `pub const LEASE_TTL_MS: u64 = 15 * 60_000; pub const PANE_GONE_GRACE_MS: u64 = 30_000;`
  - `#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)] #[serde(rename_all = "camelCase")] pub struct LeaseHolder { pub session: String, pub pane: String }`; `LeaseHolder::from_origin(o: &Origin) -> Result<Self, String>` (error `pemegang tidak diketahui: jalankan dari pane herdr`); `Display` = `session/pane`.
  - `#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")] pub enum LeaseKind { Slot { gate: GateName, slot: u8 }, Accounts { accounts: BTreeMap<String, String> } }`.
  - `#[serde(rename_all = "camelCase")] pub struct LeaseInfo { pub id: String, pub holder: LeaseHolder, #[serde(flatten)] pub kind: LeaseKind, pub acquired_ms: u64, pub expires_ms: u64 }`.
  - `pub struct LeaseBook<T> { … }` (T = sumber daya yang ikut di-drop saat lease keluar; test memakai `()`), dengan:
    - `insert(&mut self, holder, kind, now_ms, res: T) -> LeaseInfo` — id `s<n>` untuk slot, `a<n>` untuk akun, `n` naik terus.
    - `release(&mut self, id, holder) -> Result<(LeaseInfo, T), String>` — `lease <id> tidak dikenal` / `lease <id> milik pane lain`.
    - `renew(&mut self, id, holder, now_ms) -> Result<LeaseInfo, String>` — error sama.
    - `touch(&mut self, holder, now_ms) -> usize` — semua lease pemegang: `expires_ms = now + TTL`.
    - `expire(&mut self, now_ms) -> Vec<(LeaseInfo, T)>` — `expires_ms <= now`.
    - `release_holder(&mut self, holder, include_assistant: bool) -> Vec<(LeaseInfo, T)>` — slot `assistant:*` dilewati bila `!include_assistant`.
    - `release_gone(&mut self, session, present: &[String], now_ms) -> Vec<(LeaseInfo, T)>` — pane tidak ada di `present` dan `now - acquired_ms >= PANE_GONE_GRACE_MS`.
    - `list(&self) -> Vec<LeaseInfo>` (urut id numerik), `sessions(&self) -> BTreeSet<String>`, `held_accounts(&self) -> BTreeSet<(String, String)>`, `account_of(&self, holder, pool) -> Option<(String, String)>` (akun, id lease).

- [ ] **Step 1: Tulis test gagal** di `lease.rs`:
  - `ids_by_kind_and_ttl`: dua slot + satu akun → id `s1`, `s2`, `a3`; `expires_ms == acquired_ms + 900_000`.
  - `release_checks_owner`: release oleh pane lain → Err `lease s1 milik pane lain`; id asing → Err `lease s9 tidak dikenal`; pemilik → Ok dan hilang dari `list`.
  - `touch_renews_all_of_holder_only`: dua lease pane A, satu pane B; `touch(A, 60_000)` → 2, lease B tidak berubah.
  - `expire_at_boundary`: `expire(expires_ms - 1)` kosong, `expire(expires_ms)` mengembalikan lease itu.
  - `release_holder_keeps_assistant`: lease `assistant:fe` + `browser` + akun → `release_holder(A, false)` mengembalikan 2, `assistant:fe` tetap; `true` → yang tersisa juga keluar.
  - `release_gone_respects_grace_and_session`: lease pane `w1:p2` session `kerja`; `release_gone("kerja", ["w1:p1"], acquired+29_999)` kosong, `+30_000` mengembalikan lease; lease session lain tidak tersentuh.
  - `holder_from_origin`: `Origin` tanpa pane → Err berisi `pane herdr`; lengkap → `kerja/w1:p2`.
  - `lease_info_json`: `LeaseInfo` slot → JSON berisi `"kind":"slot","gate":"browser","slot":1,"holder":{"session":…,"pane":…}`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::lease`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** di `lease.rs` (`BTreeMap<u64, (LeaseInfo, T)>`).
- [ ] **Step 4: Jalankan test, pastikan lulus.** Expected: 8 passed.
- [ ] **Step 5: Commit** `feat: buku lease slot dan akun`

### Task 8: Pool akun (murni)

**Files:**
- Create: `src-tauri/src/gate/accounts.rs`
- Modify: `src-tauri/src/gate/mod.rs`

**Interfaces:**
- Produces:
  - `pub const POOLS_FILE: &str = "pools.json";` — `{"version":1,"pools":{"admin":["ADMIN1","ADMIN2"],"bo":["BO1"]}}`.
  - `pub type Pools = BTreeMap<String, Vec<String>>;`
  - `pub fn load_pools(dir: &Path) -> Result<Pools, String>` — file tidak ada → kosong; JSON rusak atau tidak valid → `Err("pools.json: <alasan>")`.
  - `pub fn validate_pools(p: &Pools) -> Result<(), String>` — nama pool `[a-z][a-z0-9_-]{0,31}`; nama akun 1–64 char tanpa karakter kontrol; tidak ada akun ganda dalam satu pool.
  - `pub enum Pick { Got(BTreeMap<String, String>), Wait(String) }`
  - `pub fn pick(pools: &Pools, wanted: &[String], held: &BTreeSet<(String, String)>) -> Result<Pick, String>` — `wanted` kosong → `Err("isi minimal satu pool")`; pool tidak dikenal → `Err("pool <p> tidak dikenal")`; nama ganda di `wanted` dihitung sekali; untuk setiap pool ambil akun pertama (urutan file) yang tidak di `held`; satu pool habis → `Wait("pool <p> habis (<n>/<n> dipakai)")`, tidak ada yang diambil.

- [ ] **Step 1: Tulis test gagal**:
  - `unpaired_pick`: pools admin `ADMIN1..3`, bo `BO1..3`; held `{(admin,ADMIN1),(admin,ADMIN2),(bo,BO1)}` → `Got {admin: ADMIN3, bo: BO2}` (indeks tidak harus sama).
  - `all_or_nothing`: admin habis → `Wait("pool admin habis (3/3 dipakai)")`.
  - `errors`: pool `qa` tidak dikenal; `wanted` kosong.
  - `load_missing_and_invalid`: tanpa file → kosong; `{"pools":{"Admin":["A"]}}` → Err berisi `pools.json`; akun ganda → Err.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::accounts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** (baca lewat `crate::datafile::read_json`).
- [ ] **Step 4: Jalankan test, pastikan lulus.** Expected: 4 passed.
- [ ] **Step 5: Commit** `feat: pool akun tanpa pasangan`

### Task 9: Lease di `GateService`

**Files:**
- Create: `src-tauri/src/gate/lease_ops.rs` (`impl GateService` untuk operasi lease)
- Modify: `src-tauri/src/gate/service.rs` (field baru `pub(super)`, panggilan di `spawn_watch`), `src-tauri/src/gate/mod.rs`

**Interfaces:**
- Consumes: Task 5, Task 7, Task 8.
- Produces (semua di `GateService`):
  - Field: `leases: Mutex<LeaseBook<LeaseRes>>` (dikunci setelah `slots`; sumber daya yang keluar di-drop **setelah** kunci dilepas, karena drop `SlotGuard` memanggil `pump`), `accounts_changed: tokio::sync::Notify`.
  - `pub(super) enum LeaseRes { Slot { guard: SlotGuard, file: std::fs::File }, Accounts }`.
  - `pub const EV_LEASES: &str = "leases-changed";` payload `{ "leases": [LeaseInfo] }`, dikirim di setiap perubahan buku lease.
  - `pub const MAX_LEASE_WAIT_S: u64 = 600;`
  - `pub async fn lease_slot(self: &Arc<Self>, gate: GateName, expect_mb: Option<u64>, holder: LeaseHolder, timeout_s: u64, out: &ReplySink) -> Result<LeaseInfo, String>` — `touch(holder)`; `wait(Need::Slot, label "lease <gate> · <holder>", out, deadline = now + min(timeout_s, 600))`; saat `Granted`: GUI mengunci file slot (coba ulang 20 × 50 ms seperti `lock_granted`; gagal → `Err("slot <n> dipakai proses lain")`), tulis holder file (`pid` GUI, cmd `lease <id> <holder>`, session pemegang), masukkan ke buku. `TimedOut`/`Denied` → `Err(reason)`; `Closed` → `Err("koneksi ditutup")`.
  - `pub async fn lease_accounts(self: &Arc<Self>, pools: Vec<String>, holder: LeaseHolder, timeout_s: u64, out: &ReplySink) -> Result<LeaseInfo, String>` — `touch(holder)`; pane sudah memegang salah satu pool → `Err("pane ini sudah memegang akun <pool> (<akun>, lease <id>)")`; loop: siapkan `accounts_changed.notified()` lebih dulu, `load_pools` + `pick` dengan `held_accounts()`; `Got` → insert; `Wait(reason)` → kirim `Waiting { reason, awaiting_user: false }` (pertama langsung, lalu tiap 30 dtk) dan tunggu notify/deadline/`out.closed()`. Habis waktu → `Err(reason)`.
  - `pub fn release_lease(self: &Arc<Self>, id: &str, holder: &LeaseHolder) -> Result<(), String>`
  - `pub fn renew_lease(self: &Arc<Self>, id: &str, holder: &LeaseHolder) -> Result<LeaseInfo, String>` (juga `touch` semua lease pemegang)
  - `pub fn release_holder(self: &Arc<Self>, holder: &LeaseHolder, include_assistant: bool) -> usize`
  - `pub fn touch(&self, holder: &LeaseHolder)`
  - `pub fn list_leases(&self) -> Vec<LeaseInfo>`
  - `pub fn expire_leases(self: &Arc<Self>)` — dipanggil di loop `spawn_watch` pada setiap sampel, sebelum `pump`.
  - Setiap lease akun yang keluar memanggil `accounts_changed.notify_waiters()`.

- [ ] **Step 1: Tulis test gagal** di `lease_ops.rs` (`#[tokio::test(start_paused = true)]`, `with_clock` dengan jam yang mengikuti waktu tokio seperti `slow_clock`):
  - `lease_holds_slot_file_until_released`: `lease_slot(browser)` → `LeaseInfo { kind: Slot { gate: browser, slot: 1 }, id: "s1" }`; `slots::is_held(dir, &browser, 1)` true; `usage()` browser 1/4; `release_lease("s1", A)` → file bebas, usage 0/4.
  - `lease_expires_after_ttl_and_next_waiter_gets_slot`: `browser_slots = 1`; A memegang; B `lease_slot(timeout 600)` menunggu; maju 899 dtk → B masih menunggu; maju ke 900 dtk (sampel baru dikirim lewat `tx`) → B dapat slot 1, lease A hilang.
  - `heavy_use_renews_leases`: lease A di t=0; `touch(A)` di t=600 dtk; di t=900 dtk lease masih ada; di t=1500 dtk hilang.
  - `renew_unknown_lease_is_error`: `renew_lease("s3", A)` → `Err("lease s3 tidak dikenal")`; renew oleh pane lain → `Err("lease s1 milik pane lain")`.
  - `lease_times_out_with_reason`: `browser_slots = 1` dipegang A; B timeout 5 → `Err` berawalan `slot browser penuh (1/1)`.
  - `last_account_goes_to_one_waiter_then_the_next`: `pools.json` admin `[ADMIN1]`; A dan B meminta `["admin"]` bersamaan → tepat satu `Ok` dengan `ADMIN1`, yang lain menerima `Waiting { reason: "pool admin habis (1/1 dipakai)", .. }`; pemilik melepas → yang lain `Ok` `ADMIN1`.
  - `one_account_per_pool_per_pane`: A memegang admin → A minta `["admin","bo"]` → `Err` berawalan `pane ini sudah memegang akun admin`.
  - `release_holder_from_agent_keeps_assistant_slot`: A memegang `assistant:fe`, `browser`, akun → `release_holder(A, false)` == 2, slot `assistant:fe` tetap dipegang.
  - `leases_changed_event`: setiap insert/release mengirim `EV_LEASES` dengan daftar terbaru.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::lease_ops`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces.
- [ ] **Step 4: Jalankan test, pastikan lulus**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::`
  Expected: PASS.
- [ ] **Step 5: Commit** `feat: lease slot dan akun di layanan gate`

### Task 10: Lepas lease saat pane ditutup

**Files:**
- Modify: `src-tauri/src/gate/lease_ops.rs`, `src-tauri/src/gate/service.rs` (`spawn_watch`), `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `crate::queue::scheduler::PaneSource` (trait yang ada, diimplementasi `Registry`), `LeaseBook::release_gone`, `LeaseBook::sessions`.
- Produces:
  - Field `pane_source: Mutex<Option<Arc<dyn PaneSource>>>`; `pub fn set_pane_source(&self, p: Arc<dyn PaneSource>)`.
  - `pub fn reap_gone_panes(self: &Arc<Self>)` — untuk setiap session di `leases.sessions()` yang `pane_source.panes(session)` mengembalikan `Some(list)`: `release_gone(session, ids, now)`. Session yang tidak terattach (`None`) dilewati.
  - `spawn_watch` memanggil `reap_gone_panes()` setiap sampel (setelah `expire_leases`). `lib.rs` memanggil `gate.set_pane_source(reg.clone())` sebelum `spawn_watch`.

- [ ] **Step 1: Tulis test gagal** (fake `PaneSource` dengan `Mutex<HashMap<String, Vec<(String, AgentStatus)>>>`):
  - `closed_pane_releases_slot_and_account`: lease slot + akun milik `kerja/w1:p2`; view `kerja` hanya `w1:p1`; maju 31 dtk + sampel → keduanya lepas, file slot bebas, penunggu akun terbangun.
  - `new_lease_survives_grace`: pane belum ada di view, maju 10 dtk + sampel → lease tetap.
  - `unattached_session_waits_for_ttl`: `panes("lain")` = `None` → lease session `lain` tetap sampai 15 menit.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::lease_ops`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: lease lepas saat pane ditutup`

### Task 11: Permintaan kontrol untuk lease

**Files:**
- Modify: `src-tauri/src/control/proto.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/cli/heavy.rs`

**Interfaces:**
- Consumes: Task 9.
- Produces:
  - `Request` baru: `SlotLease { gate: GateName, expect_mb: Option<u64>, timeout_s: u64, holder: LeaseHolder }`, `AccountLease { pools: Vec<String>, timeout_s: u64, holder: LeaseHolder }`, `LeaseRelease { id: String, holder: LeaseHolder }`, `LeaseRenew { id: String, holder: LeaseHolder }`, `LeaseReleaseHolder { holder: LeaseHolder, include_assistant: bool }`, `LeaseList`.
  - `HeavyAcquire` mendapat `#[serde(default, skip_serializing_if = "Option::is_none")] holder: Option<LeaseHolder>`; handler memanggil `gate.touch(&h)` sebelum `serve_slot`. CLI `heavy` mengisi `holder` dari `HERDR_SESSION` + `HERDR_PANE_ID` bila keduanya ada.
  - `Reply` baru: `Lease(LeaseInfo)`, `Leases { leases: Vec<LeaseInfo>, usage: Vec<GateUsage> }`, `Released { count: usize }`.
  - `SlotLease`/`AccountLease`: nol atau lebih `Waiting`, lalu `Lease` atau `Denied { reason }`. `LeaseRelease` → `Ok`/`Error`. `LeaseRenew` → `Lease`/`Error`. `LeaseReleaseHolder` → `Released`. Tanpa gate di handler → `Error { "gerbang memori belum berjalan" }`.

- [ ] **Step 1: Tulis test gagal**
  - `proto::every_variant_roundtrips` ditambah semua varian baru; `wire_format`: `{"cmd":"slotLease","gate":"browser","expectMb":null,"timeoutS":120,"holder":{"session":"s","pane":"p"}}`.
  - `handler` (server uji seperti di `heavy.rs`): `SlotLease` → `Reply::Lease` slot 1; `LeaseList` → `Leases` berisi lease itu dan usage browser 1/4; `LeaseRelease` oleh pane lain → `Error { message: "lease s1 milik pane lain" }`; `LeaseReleaseHolder` → `Released { count: 1 }`.
  - `heavy::heavy_acquire_sends_holder_from_env`: dengan env pane di-set di test (fungsi `holder_from_env(&HashMap)` murni), frame berisi `holder`; tanpa env → tidak ada field `holder`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib control:: cli::heavy`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.** Permintaan menunggu jalan di sisi async handler (seperti `HeavyAcquire`); sisanya cepat dan juga async (tanpa `spawn_blocking`).
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: protokol kontrol untuk lease`

### Task 12: Tool MCP gate dan akun

**Files:**
- Modify: `src-tauri/src/mcp/tools.rs`, `src-tauri/src/mcp/mod.rs` (test daftar tool)

**Interfaces:**
- Consumes: Task 11.
- Produces (pemegang selalu `LeaseHolder::from_origin(&ctx.origin)`; tanpa GUI → `Err("Adinverse Studio belum berjalan; lease butuh aplikasi terbuka")`):
  - `acquire_slot { gate: string, expect_mb?: int, timeout_s?: int (bawaan 120, maks 600) }` → `{granted:true, lease_id, gate, slot, expires_in_s}` atau `{granted:false, reason}`. Gate `assistant:*` → `Err("slot asisten diatur Adinverse Studio")`.
  - `release_slot { lease_id }` → `{released:true}`; id tidak berawalan `s` → `Err("bukan lease slot: <id>")`.
  - `renew_lease { lease_id }` → `{lease_id, expires_in_s}`.
  - `list_leases {}` → `{leases:[{lease_id, kind, gate?, slot?, accounts?, holder:"session/pane", mine, age_s, expires_in_s}], usage:[{gate, in_use, slots}]}`.
  - `release_by_holder {}` → `{released:n}` untuk pane pemanggil, `include_assistant: false`.
  - `lease_account { pool?: string, pools?: string[], timeout_s?: int }` → `{granted:true, lease_id, accounts:{pool:akun}}` atau `{granted:false, reason}`; `pool` dan `pools` digabung, keduanya kosong → `Err("isi pool atau pools")`.
  - `release_account { lease_id }` → `{released:true}`; id tidak berawalan `a` → `Err("bukan lease akun: <id>")`.
  - Deskripsi tool (bahasa Indonesia) menyebut aturan pakai: `acquire_slot` sebelum membuka browser dan `release_slot` setelah menutupnya; lease lepas sendiri setelah 15 menit tanpa pemakaian gate.

- [ ] **Step 1: Tulis test gagal**
  - `tools::tool_names_sorted` dan `mcp::stdio_initialize_and_list_tools`: daftar memuat 7 tool baru, tetap urut nama.
  - `lease_tools_need_gui`: `ctx` dengan control `nope` → `acquire_slot` Err berisi `belum berjalan`.
  - `lease_tools_need_pane`: origin tanpa pane → Err berisi `pane herdr`.
  - `acquire_list_release_through_gui`: server uji dengan `GateService` nyata → `acquire_slot {gate:"browser"}` → `granted:true, lease_id:"s1", slot:1`; `list_leases` → satu lease `mine:true`, usage browser `in_use:1`; `release_slot {lease_id:"a1"}` → Err `bukan lease slot`; `release_slot {lease_id:"s1"}` → `released:true`.
  - `assistant_gate_refused`: `acquire_slot {gate:"assistant:fe"}` → Err `slot asisten diatur Adinverse Studio`.
  - `lease_account_merges_pool_args`: `pools.json` admin+bo → `lease_account {pool:"admin", pools:["bo"]}` → `accounts` berisi kedua pool.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib mcp::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi** (pola `gui_capacity`: baca `Waiting` sampai balasan akhir dengan `next_reply_timeout` 60 dtk).
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: tool MCP untuk lease slot dan akun`

### Task 13: Subperintah CLI `lease`

**Files:**
- Modify: `src-tauri/src/cli/args.rs`, `src-tauri/src/cli/mod.rs`
- Create: `src-tauri/src/cli/lease.rs`

**Interfaces:**
- Consumes: Task 11; `holder_from_env` (Task 11).
- Produces:
  - `Cmd::Lease(LeaseCmd)` dengan `LeaseCmd::{ Acquire { #[arg(long)] gate: String, #[arg(long)] expect: Option<u64>, #[arg(long, default_value_t = 120)] timeout: u64 }, Account { #[arg(long = "pool", required = true)] pools: Vec<String>, #[arg(long, default_value_t = 120)] timeout: u64 }, Release { id: String }, Renew { id: String }, List }`.
  - `pub async fn run_lease(cmd: LeaseCmd, control: &str, env: &HashMap<String, String>) -> i32`:
    - `acquire` sukses → stdout hanya id (`s3`), exit 0; ditolak/habis waktu → stderr `[adinverse-studio lease] ditolak: <alasan>`, exit 75 (`EXIT_DENIED`). Gate `assistant:*` → exit 2.
    - `account` sukses → stdout `a4 admin=ADMIN3 bo=BO7`, exit 0.
    - `release`/`renew` → exit 0, error → stderr pesan, exit 1.
    - `list` → satu baris per lease: `s3  browser slot 2  kerja/w1:p2  sisa 12 mnt`, atau `a4  admin=ADMIN3  kerja/w1:p2  sisa 14 mnt`; kosong → `tidak ada lease aktif`.
    - Tanpa GUI → stderr `Adinverse Studio belum berjalan; lease butuh aplikasi terbuka`, exit 1. Tanpa pane env (kecuali `list`) → exit 2 dengan pesan `from_origin`.

- [ ] **Step 1: Tulis test gagal**
  - `args`: `lease acquire --gate browser` → `Acquire { gate: "browser", timeout: 120, .. }`; `lease account --pool admin --pool bo` → `pools == ["admin","bo"]`; `is_cli_word("lease")`.
  - `lease::acquire_prints_id_and_release` (server uji + `GateService`): exit 0, lalu `release s1` exit 0, `usage` browser 0.
  - `lease::no_gui_exit_1`, `lease::no_pane_exit_2`, `lease::list_format` (fungsi murni `lease_line(&LeaseInfo, now_ms) -> String`).
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib cli::`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.**
- [ ] **Step 4: Jalankan test, pastikan lulus** (perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: perintah lease di CLI`

### Task 14: Kuota gate di status bar

**Files:**
- Modify: `src-tauri/src/gate/service.rs` (event usage), `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs` (daftar command)
- Create: `src/lib/gates.ts`, `src/lib/gates.test.ts`
- Modify: `src/lib/api.ts`, `src/components/StatusBar.svelte`

**Interfaces:**
- Consumes: `GateService::usage`, `slot_holders`, `list_leases`.
- Produces:
  - Rust: `#[derive(Serialize, Clone, PartialEq)] #[serde(rename_all = "camelCase")] pub struct GateUsageView { pub gates: Vec<GateUsage>, pub holders: Vec<SlotHolder>, pub leases: Vec<LeaseInfo> }`; `pub fn usage_view(&self) -> GateUsageView`; `pub const EV_GATE_USAGE: &str = "gate-usage";` dikirim di akhir `pump` dan setiap perubahan lease **hanya bila berbeda** dari kiriman terakhir (`last_usage: Mutex<Option<GateUsageView>>`).
  - Command Tauri `gate_usage() -> GateUsageView` (lewat `gate_blocking`). `heavy_slots` baru dihapus di Task 15, saat panel antrean pindah.
  - TS (`api.ts`): tipe `GateUsage`, `LeaseInfo`, `GateUsageView` (`holders: SlotHolder[]`, `SlotHolder` mendapat `gate: string`); `gateUsage()`, `onGateUsage(cb)`.
  - `gates.ts`: `export const gateUsage = writable<GateUsageView | null>(null)`; `export type UsageItem = { text: string; full: boolean; title: string }`; `export function usageItems(v: GateUsageView, nowMs: number): UsageItem[]` — satu item per gate `heavy`/`browser` selalu, gate lain hanya bila `inUse > 0`, teks `heavy 1/2`, `full` bila `inUse >= slots`; item akun `akun 2 dipinjam` bila ada lease akun; `title` = baris pemegang per lease (`browser slot 2 · kerja/w1:p2 · sisa 12 mnt`, `admin=ADMIN3 · kerja/w1:p2 · sisa 14 mnt`).

- [ ] **Step 1: Tulis test gagal**
  - Rust `usage_event_only_on_change`: dua `pump` tanpa perubahan → satu event `gate-usage`; lease baru → event kedua berisi lease.
  - Vitest `gates.test.ts`: view `heavy 1/2, browser 4/4, docker 0/1` → item `heavy 1/2` (full false), `browser 4/4` (full true), tanpa `docker`; dengan satu lease akun → item `akun 1 dipinjam`; `title` item browser memuat `kerja/w1:p2` dan `sisa 12 mnt` untuk `expiresMs - now = 12 * 60_000`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- cargo test --manifest-path src-tauri/Cargo.toml --lib gate::service` lalu `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/gates.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.** `StatusBar.svelte`: muat `api.gateUsage()` sekali saat mount, dengarkan `onGateUsage`; tampilkan item `mono` sebelum label memori, item `full` memakai kelas `warn`, `title` sebagai tooltip.
- [ ] **Step 4: Jalankan test, pastikan lulus** (dua perintah yang sama). Expected: PASS.
- [ ] **Step 5: Commit** `feat: kuota gate di status bar`

### Task 15: Panel antrean menampilkan slot semua gate dan lease

**Files:**
- Modify: `src/lib/queue.ts`, `src/lib/queue.test.ts` (atau file test `slotRows` yang ada), `src/components/QueuePanel.svelte`, `src/lib/api.ts` (hapus `heavySlots`), `src-tauri/src/app/commands.rs` + `src-tauri/src/lib.rs` (hapus command `heavy_slots`), `CHANGELOG.md`, `docs/mcp.md`

**Interfaces:**
- Consumes: `gateUsage` store dan `GateUsageView.holders` (Task 14), `SlotHolder.gate` (Task 5).
- Produces:
  - `slotRows(list: SlotHolder[], activeSession)` → teks `heavy · slot 1 · <pemegang>`; urut gate lalu slot.
  - `export function leaseRows(leases: LeaseInfo[], activeSession: string | null, nowMs: number): { text: string; other: string | null }[]` — `s3 · browser slot 2 · w1:p2 · sisa 12 mnt` (session aktif), atau dengan `OTHER_HOLDER` dan `other = session` untuk session lain.

- [ ] **Step 1: Tulis test gagal** (vitest): `slotRows` dengan slot heavy 1 dan browser 2 → dua baris berurutan dengan awalan gate; `leaseRows` untuk session aktif dan session lain; lease akun → `a4 · admin=ADMIN3 · …`.
- [ ] **Step 2: Jalankan, pastikan gagal**
  Run: `herdr-shell-cli heavy -- pnpm exec vitest run src/lib/queue.test.ts`
  Expected: FAIL.
- [ ] **Step 3: Implementasi.** `QueuePanel.svelte` memakai store `gateUsage` (tanpa interval 5 dtk lagi; event sudah berbasis perubahan), menampilkan bagian "Slot" (semua gate) dan bagian "Lease" di bawahnya dengan gaya baris yang sama. `docs/mcp.md`: daftar 7 tool baru dan contoh `pools.json` generik. `CHANGELOG.md`: bagian `[Unreleased]` → "Ditambahkan": gate bernama (`heavy`, `browser`), `heavy --gate`, lease slot lintas perintah (lepas saat pane ditutup atau 15 menit tanpa pemakaian), pool akun dari `pools.json`, kuota di status bar dan panel antrean.
- [ ] **Step 4: Verifikasi penuh**
  Run: `HEAVY="herdr-shell-cli heavy --" pnpm ci:local`
  Expected: vitest PASS, cargo test PASS, `tauri build --debug --no-bundle` sukses.
- [ ] **Step 5: Uji manual** (build debug): dari satu pane agent, `adinverse-studio-cli lease acquire --gate browser` → status bar `browser 1/4`; tutup pane itu → dalam ±30 dtk status bar `browser 0/4`; `adinverse-studio-cli heavy -- sleep 5` tetap memakai `heavy.slot1.lock`.
- [ ] **Step 6: Commit** `feat: panel antrean menampilkan semua gate dan lease`
