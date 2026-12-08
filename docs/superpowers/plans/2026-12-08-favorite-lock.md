# Kunci favorit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Favorit space punya status aktif (terkunci) / selesai; GUI menolak menutup atau menghapus favorit aktif, agent menandai selesai lewat MCP, dan hook nanti bisa bertanya lewat CLI.

**Architecture:** Field `done` menumpang di `favoriteSpaces` (`state.json`). Frontend tetap satu-satunya penulis selama app jalan: MCP `mark_done` → control socket → app memancarkan event `favorite-done` → frontend `updatePrefs`. CLI dan `favorite_status` membaca `state.json` langsung (read-only), jadi jalan tanpa app.

**Tech Stack:** Rust (Tauri 2, clap, tokio, serde), Svelte 5 + TS, vitest, `@hugeicons/core-free-icons`.

**Spec:** `docs/superpowers/specs/2026-12-08-favorite-lock-design.md`

## Global Constraints

- Semua teks UI dan pesan error berbahasa Indonesia, gaya yang sudah ada.
- Tooltip / keterangan kunci persis: `Favorit belum selesai`.
- `done` lenient: tidak ada / bukan boolean = `false`; diserialisasi hanya bila `true` (Rust `skip_serializing_if`, TS: hapus key saat false).
- Exit CLI `favorite status`: `0` boleh, `3` terkunci, `1` error.
- Tidak ada tool MCP untuk memfavoritkan, membuka kunci, atau menghapus favorit.
- Tidak ada dependency baru. Tidak ada data klien (altara/klickers/ticket) di repo ini, termasuk contoh dan tes.
- Verifikasi akhir: `pnpm ci:local` (pakai `HEAVY=` sesuai kebiasaan; `CARGO_BUILD_JOBS=2`).

## Review Focus

1. **Path dengan trailing slash, symlink, atau `..`** (`/a/wt/` vs `/a/wt`): harus dianggap sama. Tes di Task 1 (`normalize_*`).
2. **Favorit di session lain dengan path sama**: CLI mengunci bila salah satu aktif. Tes di Task 1 (`any_active_locks`).
3. **Pilihan massal campuran** (1 favorit aktif + 2 biasa): seluruh aksi tutup/hapus massal nonaktif dan menyebut nama favoritnya, bukan diam-diam melewati. Tes di Task 6 (`bulk menu disables close when a selected favorite is locked`).
4. **Favoritkan ulang setelah selesai**: hapus lalu favoritkan lagi = aktif lagi (`done` tidak terbawa). Tes di Task 5 (`toggleFavorite drops done`).
5. **`mark_done` saat app tidak jalan / path bukan favorit**: error jelas, tidak menulis `state.json`. Tes di Task 3 dan Task 4.

---

### Task 1: Data `done` dan logika kunci (Rust)

**Files:**
- Modify: `src-tauri/src/app/persist.rs:245-255` (`FavSpace`)
- Create: `src-tauri/src/favorites.rs` (+ `mod favorites;` di `src-tauri/src/lib.rs`)
- Test: tes inline di kedua file

**Interfaces:**
- Produces:
  - `FavSpace.done: bool` (`#[serde(default, deserialize_with = "lenient_bool", skip_serializing_if = "std::ops::Not::not")]`)
  - `favorites::normalize(p: &Path) -> PathBuf` — `canonicalize` bila ada, kalau tidak pembersihan leksikal (`.`/`..`, trailing slash).
  - `favorites::locking<'a>(favs: &'a [FavSpace], target: &Path) -> Vec<&'a FavSpace>` — favorit `done == false` ber-`path` yang sama dengan `target` atau di dalamnya.
  - `favorites::owner<'a>(favs: &'a [FavSpace], target: &Path) -> Option<&'a FavSpace>` — favorit ber-`path` yang sama dengan `target` atau induk terdekatnya (path terpanjang).
  - `favorites::load_favs(data_dir: &Path) -> std::io::Result<Vec<FavSpace>>` — baca `data_dir/STATE_FILE`; tidak ada file = `Ok(vec![])`; JSON rusak = `Err` (beda dengan `persist::load` yang memaafkan).

- [ ] **Step 1: Tes gagal di `persist.rs`**: `fav_done_is_lenient_and_skipped_when_false` — `{"session":"s","workspaceId":"w","done":"x"}` → `done == false`; `done: true` diserialisasi `"done":true`; `false` tidak punya key `done`.
- [ ] **Step 2: Tes gagal di `favorites.rs`**:
  - `normalize_trailing_slash_and_dots`: `/a/b/` dan `/a/x/../b` → `/a/b` (path tidak ada di disk).
  - `locking_same_and_inside`: favorit aktif `/r/wt`; target `/r/wt` dan `/r` → terkunci; target `/r/wt2` dan `/r/wt/sub` → tidak.
  - `done_and_pathless_never_lock`: favorit `done: true` dan favorit tanpa `path` tidak muncul.
  - `any_active_locks`: dua favorit path sama, satu `done`, satu aktif → 1 hasil.
  - `owner_picks_deepest`: favorit `/r` dan `/r/wt`, target `/r/wt/src` → `/r/wt`.
  - `load_favs_missing_ok_corrupt_err` (tempdir).
- [ ] **Step 3:** `cd src-tauri && cargo test --lib favorites persist` → FAIL (belum ada).
- [ ] **Step 4:** Implementasi sesuai Interfaces. Perbarui pembuat `FavSpace` di tes lama (`done: false`).
- [ ] **Step 5:** `cargo test --lib favorites persist` → PASS.
- [ ] **Step 6: Commit** `feat: status selesai pada favorit space`

### Task 2: CLI `favorite status <path>`

**Files:**
- Modify: `src-tauri/src/cli/args.rs` (`Cmd::Favorite(FavoriteCmd)`, `FavoriteCmd::Status { path: PathBuf }`, doc `/// Status kunci favorit (untuk hook)`)
- Modify: `src-tauri/src/cli/mod.rs` (dispatch)
- Test: tes inline `cli/mod.rs` (pola tes yang ada, tempdir sebagai `data_dir`)

**Interfaces:**
- Consumes: `favorites::{load_favs, locking}`.
- Produces: `cli::favorite_status(data_dir: &Path, target: &Path) -> (i32, String)` — kode exit + teks stdout/stderr.

Teks: terkunci → satu baris per favorit `terkunci: <label> (<session>) <path>`; boleh → `boleh: <path>`; error → `state tidak terbaca: <e>` dengan kode 1.

- [ ] **Step 1: Tes gagal** `favorite_status_codes`: tanpa `state.json` → 0; favorit aktif sama path → 3 dan teks memuat label; `done: true` → 0; `state.json` berisi `{` → 1.
- [ ] **Step 2:** `cargo test --lib favorite_status` → FAIL.
- [ ] **Step 3:** Implementasi; dispatch memanggil tanpa runtime/control (tidak butuh app). Output kode 3 ke stdout, kode 1 ke stderr.
- [ ] **Step 4:** PASS. Cek manual: `cargo run --bin adinverse-studio-cli -- favorite status /tmp; echo $?` → `0`.
- [ ] **Step 5: Commit** `feat: perintah CLI status kunci favorit`

### Task 3: Control `FavoriteDone`

**Files:**
- Modify: `src-tauri/src/control/proto.rs` (`Request::FavoriteDone { path: String }`)
- Modify: `src-tauri/src/control/handler.rs` (`AppControl.favorites: Option<FavoriteBridge>`, cabang di `handle_sync`)
- Modify: `src-tauri/src/lib.rs:188` (wiring), `src-tauri/src/cli/mod.rs:372,387,410` dan `src-tauri/src/cli/hook.rs:314` (`favorites: None`)
- Test: `src-tauri/src/control/tests.rs`

**Interfaces:**
- Produces:
  - `pub type FavoriteBridge = Arc<dyn Fn(&str) -> Result<crate::app::persist::FavSpace, String> + Send + Sync>` di `handler.rs`: terima path, kembalikan favorit yang ditandai, atau pesan error.
  - Implementasi app di `lib.rs`: `favorites::load_favs(data_dir)` → `owner(path)`; tidak ada → `Err("bukan favorit: <path>")`; ada → `app.emit("favorite-done", json!({"session":…, "workspaceId":…}))`, `Ok(fav.clone())`.
  - Reply sukses: `Reply::Json(json!({"session":…, "workspaceId":…, "label":…}))`.
  - `favorites: None` → `Reply::Error { message: "Adinverse Studio belum berjalan" }`.

- [ ] **Step 1: Tes gagal** di `control/tests.rs`: bridge palsu yang mencatat panggilan → frame `{"cmd":"favoriteDone","path":"/r/wt"}` dibalas `Json` dan bridge dipanggil sekali; bridge `Err("bukan favorit: /x")` → `Reply::Error` dengan pesan itu; `favorites: None` → error belum berjalan.
- [ ] **Step 2:** `cargo test --lib control` → FAIL.
- [ ] **Step 3:** Implementasi + wiring.
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** `feat: kanal kontrol untuk menandai favorit selesai`

### Task 4: MCP `mark_done` dan `favorite_status`

**Files:**
- Modify: `src-tauri/src/mcp/tools.rs` (fungsi tool, `tool_list()` urut nama, `call()`)
- Test: `src-tauri/src/mcp/mod.rs` (tes JSON-RPC yang ada)

**Interfaces:**
- Consumes: `Request::FavoriteDone`, `favorites::{load_favs, owner, locking}`.
- Produces:
  - `fn target_path(ctx: &McpCtx, path: Option<String>) -> Result<PathBuf, String>`: `path` bila ada; kalau tidak `git -C <ctx.cwd> rev-parse --show-toplevel`, fallback `ctx.cwd`; tanpa cwd → error `path tidak diketahui`.
  - `mark_done(path: Option<String>, ctx) -> Result<Value, String>`: `ask_gui(FavoriteDone)`; `None` (app tidak jalan) → `Err("Adinverse Studio belum berjalan; favorit tidak bisa ditandai selesai")`, tanpa menulis file.
  - `favorite_status(path: Option<String>, ctx) -> Result<Value, String>`: `{ "path", "favorite": bool, "done": bool, "locked": bool }` dari `state.json` (favorite/done dari `owner`, locked dari `locking`).
- Deskripsi tool: `mark_done` — "Tandai space favorit tempat kamu bekerja sebagai selesai, supaya boleh dibersihkan. Panggil hanya setelah kerja di space itu benar-benar selesai." `favorite_status` — "Status favorit sebuah path: favorit, selesai, terkunci."

- [ ] **Step 1: Tes gagal**: `tools/list` memuat kedua nama; `favorite_status` dengan `state.json` tempdir (favorit aktif `/r/wt`) dan `path:"/r/wt"` → `locked:true`; `mark_done` tanpa server kontrol → error belum berjalan.
- [ ] **Step 2:** `cargo test --lib mcp` → FAIL.
- [ ] **Step 3:** Implementasi.
- [ ] **Step 4:** PASS.
- [ ] **Step 5:** Tambah keduanya di `docs/mcp.md` bagian `## Tools`, dan `favorite status` + kode exit di dokumen CLI yang sama.
- [ ] **Step 6: Commit** `feat: tool MCP mark_done dan favorite_status`

### Task 5: Frontend data favorit

**Files:**
- Modify: `src/lib/api.ts:34` (`FavSpace.done?: boolean`), `src/lib/favorites.ts`
- Modify: `src/App.svelte` (listener)
- Test: `src/lib/favorites.test.ts`

**Interfaces:**
- Produces (di `favorites.ts`):
  - `FavRow.done: boolean`
  - `isLockedFav(favs: FavSpace[], session: string, view: SessionView | undefined, ws: Workspace): boolean` — favorit yang cocok (`liveSpace`) dan `!done`.
  - `isDoneFav(...same): boolean | null` — `null` bila bukan favorit.
  - `setFavDone(favs: FavSpace[], session: string, workspaceId: string, done: boolean): FavSpace[]` — array sama bila tidak berubah; `done:false` menghapus key.
  - `toggleFavorite` (yang ada): entri baru tanpa `done`.
- Produces (di `api.ts`): `onFavoriteDone(cb: (p: { session: string; workspaceId: string }) => void): Promise<UnlistenFn>` pada event `favorite-done`.
- `App.svelte`: `onFavoriteDone` → `updatePrefs({ favoriteSpaces: setFavDone(get(prefs).favoriteSpaces, p.session, p.workspaceId, true) })`.

- [ ] **Step 1: Tes gagal**: `setFavDone` set/unset/sama-array; `isLockedFav` aktif → true, done → false, bukan favorit → false; `toggleFavorite drops done` (favorit `done:true` dihapus lalu ditambah → tanpa `done`); `favoriteRows` meneruskan `done`.
- [ ] **Step 2:** `pnpm exec vitest run src/lib/favorites.test.ts` → FAIL.
- [ ] **Step 3:** Implementasi + listener.
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** `feat: status selesai favorit di frontend`

### Task 6: Menu dan penjaga tutup/hapus

**Files:**
- Modify: `src/lib/menus.ts` (`spaceMenu`, `bulkSpaceMenu`)
- Modify: `src/components/Sidebar.svelte` (handler menu, `closeSpace`, `removeWorktree`, `closeSpaces`, `removeWorktrees`)
- Modify: `src/components/QueuePanel.svelte` (`closeSpace`)
- Test: `src/lib/menus.test.ts`

**Interfaces:**
- Consumes: `isLockedFav`, `isDoneFav`, `setFavDone`.
- Produces:
  - `export const FAV_LOCKED = 'Favorit belum selesai'` di `menus.ts`.
  - `spaceMenu` ctx tambah `done: boolean | null` (null = bukan favorit). Favorit: item `markDone` "Tandai selesai" (bila `done === false`) atau `markActive` "Tandai belum selesai" (bila `true`), setelah item favorit. `done === false` → `close` dan `removeWorktree` `disabled: true, title: FAV_LOCKED`.
  - `bulkSpaceMenu` ctx tambah `locked: string[]` (nama space favorit aktif dalam pilihan). Tidak kosong → `close` dan `removeWorktrees` disabled, `title: \`${FAV_LOCKED}: ${locked.join(', ')}\``.
  - Penjaga di fungsi aksi Sidebar: favorit aktif → `toast(FAV_LOCKED + ': ' + nama)` dan return sebelum konfirmasi. QueuePanel `closeSpace`: cek `isLockedFav` untuk `t.spec.session` / `t.workspaceId`, set `error = FAV_LOCKED`.

- [ ] **Step 1: Tes gagal** di `menus.test.ts`: favorit aktif → `close`/`removeWorktree` disabled dengan title `Favorit belum selesai` dan ada `markDone`; favorit selesai → enabled dan ada `markActive`; bukan favorit → tidak ada keduanya; `bulk menu disables close when a selected favorite is locked` (title memuat nama).
- [ ] **Step 2:** `pnpm exec vitest run src/lib/menus.test.ts` → FAIL.
- [ ] **Step 3:** Implementasi menu, handler `markDone`/`markActive` (`setFavDone`), penjaga.
- [ ] **Step 4:** PASS, lalu `pnpm exec vitest run` penuh (tes sidebar lain ikut).
- [ ] **Step 5: Commit** `feat: favorit aktif tidak bisa ditutup atau dihapus`

### Task 7: Simbol gembok / centang

**Files:**
- Modify: `src/components/SpaceItem.svelte` (prop `favDone?: boolean | null`), pemanggilnya di `SpaceGroup.svelte`/`Sidebar.svelte`
- Modify: `src/components/FavoritesList.svelte`

**Interfaces:**
- Consumes: `isDoneFav`, `FavRow.done`.
- Ikon: `SquareLock02Icon` (aktif), `CheckmarkCircle02Icon` (selesai), ukuran 12, warna `--dim`; bintang favorit tampil terus (tidak hanya saat hover) bila favorit.
- sr-only: `, favorit, terkunci` / `, favorit, selesai`.

- [ ] **Step 1:** Implementasi; tidak ada logika baru (sudah dites di Task 5–6).
- [ ] **Step 2:** `pnpm exec svelte-check` (atau script check yang ada) → 0 error.
- [ ] **Step 3: Commit** `feat: simbol kunci dan selesai pada favorit`

### Task 8: Dokumen dan verifikasi

**Files:**
- Modify: `CHANGELOG.md` (`## [Unreleased]`: Ditambahkan — kunci favorit, `mark_done`, `favorite_status`, `favorite status`)
- Modify: `docs/manual-checklist.md` (baris: favoritkan → tutup/hapus ditolak; `mark_done` dari agent → gembok jadi centang → tutup berhasil; CLI exit 3/0)
- Modify: spec awal `docs/superpowers/specs/2026-11-26-herdr-shell-design.md` poin 20: satu kalimat rujukan ke spec kunci favorit.

- [ ] **Step 1:** Tulis dokumen.
- [ ] **Step 2:** `pnpm ci:local` → semua lulus (vitest, cargo test --lib, tauri build debug).
- [ ] **Step 3: Commit** `docs: kunci favorit`
