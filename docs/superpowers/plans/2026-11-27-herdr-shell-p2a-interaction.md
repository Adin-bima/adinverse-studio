# Herdr Shell — Plan 2a: Interaksi (menu, rename, palette, seen, layout, warna, favorit, cermin)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Semua interaksi GUI di atas fondasi Plan 1: klik kanan pane (menu GUI, hit-test, Shift+klik kanan passthrough), menu konteks space / header grup / tab session / tab herdr, rename inline dan popover, konfirmasi tutup/stop/hapus worktree, command palette, seen/unread + navigasi agent, preset layout, warna space + branch git, favorit, dan tukar sisi layout.

**Architecture:** Backend Rust tetap pemegang I/O: allowlist `herdr_call` diperluas, `SessionView` membawa layout tab fokus (rect pane) dan `stateChangeSeq` per pane, `Persisted` menampung preferensi GUI baru, command kecil untuk git (branch, dirty) dan watcher `.git/HEAD`. Frontend Svelte: semua aturan (hit-test, isi menu, urutan agent, skor palette, preset layout, urutan panel) berupa fungsi murni di `src/lib/*.ts` dengan test vitest; komponen hanya merender dan memanggil API.

**Tech Stack:** sama dengan Plan 1 (Tauri 2, Rust, Svelte 5 + Vite + TS, Hugeicons, xterm.js 5.5.0, vitest 3.2, pnpm 10) + `notify = "8.2.0"` (watch `.git/HEAD`; dipakai ulang Plan 2b), `tauri-plugin-opener = "2.5.0"` + `@tauri-apps/plugin-opener@2.5.0` (buka folder di file manager OS), `tauri-plugin-clipboard-manager = "2.3.0"` + `@tauri-apps/plugin-clipboard-manager@2.3.0` (salin/tempel). **Verifikasi versi** sebelum menambah: `cargo search notify --limit 1`, `cargo search tauri-plugin-opener --limit 1`, `cargo search tauri-plugin-clipboard-manager --limit 1`, `npm view @tauri-apps/plugin-opener version`, `npm view @tauri-apps/plugin-clipboard-manager version`; pakai versi stabil terbaru dengan mayor yang sama bila angka di atas tidak ada.

**Spec:** `docs/superpowers/specs/2026-11-26-herdr-shell-design.md` (poin 7, 8, 9, 10, 18, 20, 22, 23; bagian "Klik kanan di pane", "Rename"; spike 5–6)

**Prasyarat:** Plan 1 selesai (Task 11 sidebar + bar tab herdr sudah ada: `Sidebar.svelte`, `SpaceGroup.svelte`, `SpaceItem.svelte`, `AgentList.svelte`, `HerdrTabBar.svelte`, `WorktreeForm.svelte`).

Rencana saudara: Plan 2b = file explorer + viewer + mention (`2026-11-27-herdr-shell-p2b-explorer.md`); Plan 2c = pengingat + MCP + memory watcher + antrian (`2026-11-27-herdr-shell-p2c-agents-tools.md`). Plan 3 = tear-off window + drag & drop (tidak di sini; "Pindah ke atas / bawah" di menu space dan grup ikut Plan 3).

## Global Constraints

- herdr ≥ 0.8.0, protocol 19. Beda protocol → tetap jalan + peringatan di status bar. Method tidak dikenal → pesan error jelas, tidak crash.
- **Lintas OS: Linux, macOS, Windows.** Transport socket = `interprocess` local socket. Path socket hanya dari `herdr session list`. Spawn herdr: Linux/macOS lewat login shell, Windows path absolut `herdr.exe`. Setiap spawn membuang env `HERDR_*`.
- Shortcut GUI hanya `Ctrl+Shift+…` (Linux/Windows) / `Cmd+Shift+…` (macOS), dicocokkan dengan `KeyboardEvent.code`; sisanya ke xterm.js. Pengecualian yang disebut spec saja: `F2` (rename space saat fokus di sidebar), `Alt+Shift+↑/↓` (Plan 3).
- Wire format herdr: JSON per baris, RPC satu koneksi per request; status agent `idle | working | blocked | done | unknown`; status dari event `pane.updated`, bukan subscription `pane.agent_status_changed`.
- GUI tidak pernah mengubah config herdr. TUI chrome disembunyikan dengan crop (`layout.area`, `ptySize`), bukan config.
- Semua method herdr dari frontend lewat `herdr_call` + `ALLOWED_METHODS`; method baru wajib ditambahkan ke allowlist beserta test.
- **Teks di sidebar tidak pernah dipotong**: tanpa ellipsis, `overflow-wrap: anywhere`. Berlaku juga untuk Favorit, isi menu konteks, dan hasil palette. Label space dari herdr ditampilkan apa adanya.
- Semua ikon dari Hugeicons (`@hugeicons/core-free-icons` 4.4.0 + `@hugeicons/svelte` 1.1.5, `HugeiconsIcon`, stroke rounded; 16 px padat, 18 px tombol bar). Tanpa emoji/glyph teks sebagai ikon (chevron grup memakai ikon, bukan ▾/▸ teks bila belum). Nama ikon dicek di paket sebelum dipakai.
- Copy UI berbahasa Indonesia, persis seperti di spec ("Rename…", "Warna", "Tab baru di space ini", "Salin path", "Buka folder", "Tutup space", "Hapus worktree…", "Favoritkan", "Hapus dari favorit", "Simpan layout ini…", "Tukar sisi layout", "Salin isi layar", "Tempel", "Tutup pane").
- Semua struct yang dikirim ke frontend: `#[serde(rename_all = "camelCase")]`; field baru di `Persisted` memakai `#[serde(default)]` agar `state.json` lama tetap terbaca.
- **Keamanan memori mesin (wajib):** setiap `cargo`, `pnpm build`, `pnpm exec vitest`, `pnpm tauri …` dijalankan lewat `<ws>/run/heavy` dengan `CARGO_BUILD_JOBS=2`; cek `/home/u/Workspaces/alpha/run/memstatus` dulu (memguard harus hidup). **Jangan pernah mengubah `[profile.*]` di `Cargo.toml`.** Maks 2 agent paralel, hanya di worktree terpisah. Tidak ada vite dev server / browser headless tambahan di luar yang diminta step.
- Test scoped per task (contoh `cargo test --lib model::`, `pnpm exec vitest run src/lib/menus.test.ts`); build penuh hanya di task verifikasi terakhir.
- Commit diakhiri `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; tidak push kecuali diminta.

## Review Focus

1. Klik kanan di pane mengenai pane yang benar dengan crop aktif dan dua client (TUI terminal + GUI) beda ukuran; menu TUI tidak pernah terbuka; Shift+klik kanan sampai ke program di pane. (Task 1, 4, 6)
2. Rename gagal di API → nama lama kembali + pesan singkat; kosong → nama otomatis herdr (label `null`/kosong sesuai spike). (Task 5)
3. Hapus worktree: konfirmasi selalu menampilkan path + peringatan perubahan belum di-commit; `force` hanya bila centang dipilih. (Task 5)
4. Seen/unread tidak menandai semua agent lama sebagai belum dilihat saat app start; tanda hilang setelah pane terlihat ≥1 s, bukan seketika. (Task 7)
5. `state.json` dari Plan 1 terbaca tanpa kehilangan tab/collapse setelah field baru ditambah. (Task 2)

---

### Task 1: Spike 5 + 6 — koordinat `pane.layout` dua client, field `seen`

Tidak ada kode produk. Hasil menentukan konstanta Task 4 dan Task 7.

**Files:**
- Modify: `spikes/probe.py` (tambah subperintah `layout <session>` dan `agents <session>` bila belum ada)
- Create: `docs/spikes/2026-11-27-p2-spikes.md`

**Interfaces:**
- Produces di bagian "Konstanta":
  - `LAYOUT_COORDS` = `last_resized_client | largest_client | smallest_client | server_virtual` (milik siapa `panes[].rect` saat dua client beda ukuran).
  - `LAYOUT_EVENT_HAS_PANES` = `yes|no` (apakah `layout_updated.data.layout` memuat `panes[]` + `splits[]` lengkap seperti `pane.layout`).
  - `SEEN_SOURCE` = `server | gui` (`server` hanya bila `agent.list` / view agent mengembalikan field `seen` yang berubah saat pane dilihat).
  - `STATE_SEQ_IN_PANE_UPDATED` = `yes|no` (apakah `pane_updated.data.pane` memuat `state_change_seq`).
  - `PANE_RENAME_RESET` = nilai `label` yang mengembalikan nama otomatis (`null` atau `""`), sama untuk `tab.rename` / `workspace.rename` bila berbeda.

- [ ] **Step 1: Session uji** — `herdr --session hs-spike2` di PTY Python (seperti spike P1, tanpa tmux), buat 1 space dengan 3 pane (split kanan lalu bawah), jalankan `cat` di satu pane.
- [ ] **Step 2: Spike 5** — client A 120×40, client B 200×60, keduanya attach. Panggil `python3 spikes/probe.py call hs-spike2 pane.layout '{}'` setelah: (a) A terakhir resize, (b) B terakhir resize, (c) A diketik terakhir. Bandingkan `area` + `panes[].rect` dengan ukuran tiap client. Juga subscribe dan catat satu event `layout_updated` lengkap. Catat `LAYOUT_COORDS`, `LAYOUT_EVENT_HAS_PANES`. Bila rect bukan milik client GUI: tulis rumus hitung ulang dari `splits[].ratio` terhadap area GUI (dipakai Task 4).
- [ ] **Step 3: Spike 6** — `python3 spikes/probe.py call hs-spike2 agent.list '{}'` dengan agent palsu (`pane.report_agent` dengan status `working` → `done`), lalu fokus pane itu dari client; bandingkan sebelum/sesudah. Coba juga view agent dengan field bawaan `seen` dan `state_change_seq` (enum `AgentViewBuiltinField` di skema). Catat `SEEN_SOURCE`, `STATE_SEQ_IN_PANE_UPDATED`.
- [ ] **Step 4: Rename reset** — `pane.rename {pane_id, label:null}`, `tab.rename {tab_id, label:""}`, `workspace.rename {workspace_id, label:""}`; catat label hasil di snapshot → `PANE_RENAME_RESET`.
- [ ] **Step 5: Bersihkan + commit**

```bash
herdr session stop hs-spike2 && herdr session delete hs-spike2
git add spikes/probe.py docs/spikes/2026-11-27-p2-spikes.md
git commit -m "spike: pane.layout coords with two clients, agent seen field"
```

---

### Task 2: Backend — allowlist, layout tab fokus, seq per pane, preferensi, git

**Files:**
- Modify: `src-tauri/src/app/registry.rs` (`ALLOWED_METHODS`), `src-tauri/src/model/mod.rs`, `src-tauri/src/app/persist.rs`, `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`
- Create: `src-tauri/src/git.rs`, `src-tauri/src/watch.rs`
- Modify: `src/lib/types.ts`, `src/lib/api.ts`, `src/lib/stores.ts`

**Interfaces:**
- `ALLOWED_METHODS` ditambah: `workspace.rename, tab.rename, pane.rename, pane.split, pane.zoom, pane.move, pane.close, pane.read, pane.layout, pane.send_text, pane.send_input, layout.apply, layout.export, agent.list`. Tetap ditolak: `server.*`, `workspace.move*`, `tab.move` (Plan 3).
- Model (camelCase ke frontend):
  - `pub struct LayoutPane { pub pane_id: String, pub rect: Rect, pub focused: bool }`
  - `pub struct LayoutSplit { pub id: String, pub direction: SplitDirection, pub ratio: f32, pub rect: Rect }`, `pub enum SplitDirection { Right, Down }` (serde lowercase)
  - `pub struct TabLayout { pub tab_id: String, pub workspace_id: String, pub area: Rect, pub panes: Vec<LayoutPane>, pub splits: Vec<LayoutSplit>, pub zoomed: bool }`
  - `SessionView` + `pub layout: Option<TabLayout>` (tab fokus; `layout_area` tetap ada = `layout.area`). Diisi dari snapshot `layouts` bila ada; `layout_updated` untuk tab fokus mengganti `layout` di tempat bila `LAYOUT_EVENT_HAS_PANES = yes`, selain itu `NeedsResync`.
  - `Pane` + `pub state_change_seq: u64` (dari `agents[].state_change_seq`, default 0; `pane_updated` memperbaruinya bila field ada).
- Persist (`Persisted`, semua `#[serde(default)]`):
  - `pub colors: HashMap<String, u8>` — kunci `repo:<repoKey>` atau `ws:<session>:<workspaceId>`, nilai 0..=7.
  - `pub favorite_spaces: Vec<FavSpace>`, `pub struct FavSpace { pub session: String, pub workspace_id: String, pub label: String }` (label terakhir yang dilihat, untuk tampilan saat session tidak terbuka).
  - `pub favorite_sessions: Vec<FavSession>`, `pub struct FavSession { pub name: String, pub auto_open: bool }`.
  - `pub seen: HashMap<String, HashMap<String, u64>>` — session → pane_id → `state_change_seq` yang sudah dilihat.
  - `pub layouts: Vec<SavedLayout>`, `pub struct SavedLayout { pub name: String, pub root: serde_json::Value }` (tanpa `pane_id`).
  - `pub mirrored: bool` (default `false`).
- Git (`src-tauri/src/git.rs`, menjalankan binary `git`, tanpa crate git):
  - `pub async fn current_branch(checkout: &Path) -> Option<String>` — `git -C <p> branch --show-current`; kosong (detached) → `None`.
  - `pub async fn is_dirty(checkout: &Path) -> Result<bool, String>` — `git -C <p> status --porcelain=v1 -uall` tidak kosong.
  - `pub fn head_file(checkout: &Path) -> Option<PathBuf>` — baca `.git`: folder → `.git/HEAD`; file `gitdir: <x>` (worktree linked) → `<x>/HEAD`.
- Watch (`src-tauri/src/watch.rs`, dipakai ulang Plan 2b):
  - `pub struct Watcher` (bungkus `notify::RecommendedWatcher`, debounce 150 ms per path)
  - `pub fn Watcher::new(on_change: Box<dyn Fn(PathBuf) + Send + Sync>) -> Result<Watcher, String>`
  - `pub fn watch(&self, path: &Path) -> Result<(), String>`, `pub fn unwatch(&self, path: &Path)`, `pub fn set(&self, paths: &[PathBuf])` (ganti seluruh set path yang diawasi).
- Command Tauri baru: `git_branch(path: String) -> Option<String>`, `git_dirty(path: String) -> bool`, `watch_heads(paths: Vec<String>)` (mengawasi `head_file` tiap path; perubahan → event `branch-changed { path, branch: string | null }`).
- Plugin: `tauri_plugin_opener::init()`, `tauri_plugin_clipboard_manager::init()`; capability `opener:allow-open-path`, `opener:allow-reveal-item-in-dir`, `clipboard-manager:allow-read-text`, `clipboard-manager:allow-write-text`.
- TS: `types.ts` meniru `TabLayout`, `LayoutPane`, `LayoutSplit`, `Pane.stateChangeSeq`, `SessionView.layout`; `api.ts`: `gitBranch`, `gitDirty`, `watchHeads`, `onBranchChanged`; `stores.ts`: `prefs` writable (seluruh `Persisted`) + `export function updatePrefs(patch: Partial<Persisted>): void` (gabung, lalu `savePersisted`, debounce 300 ms). `persist()` lama memakai `updatePrefs`.

- [ ] **Step 1: Test gagal**

```rust
#[test] fn old_state_json_still_loads() {
    let dir = tempfile::tempdir().unwrap(); let p = dir.path().join("state.json");
    std::fs::write(&p, r#"{"openTabs":["a"],"active":"a","collapsed":{"a":["r"]},"sidebarWidth":300,"sidebarOpen":false}"#).unwrap();
    let s = load(&p);
    assert_eq!(s.open_tabs, vec!["a"]); assert_eq!(s.sidebar_width, 300);
    assert!(s.favorite_spaces.is_empty()); assert!(!s.mirrored); assert!(s.layouts.is_empty());
}
#[test] fn new_methods_allowed_moves_not() {
    for m in ["workspace.rename","tab.rename","pane.rename","pane.split","pane.zoom","pane.move","pane.close","pane.read","pane.layout","layout.apply","layout.export","agent.list","pane.send_text","pane.send_input"] { assert!(check_method(m).is_ok(), "{m}"); }
    for m in ["workspace.move","workspace.move_block","tab.move","server.stop"] { assert!(check_method(m).is_err(), "{m}"); }
}
#[test] fn layout_from_snapshot_and_event() {
    let mut v = small();
    assert!(v.layout.as_ref().is_some_and(|l| !l.panes.is_empty()));
    let tab = v.focused_tab_id.clone().unwrap();
    let ev = env("layout_updated", json!({"layout": {"tab_id": tab, "workspace_id": WS, "zoomed": false, "focused_pane_id": PANE,
        "area": {"x":36,"y":1,"width":100,"height":40},
        "panes": [{"pane_id": PANE, "focused": true, "rect": {"x":36,"y":1,"width":50,"height":40}}],
        "splits": [{"id":"s1","direction":"right","ratio":0.5,"rect":{"x":36,"y":1,"width":100,"height":40}}]}}));
    assert!(matches!(v.apply(&ev), Applied::Updated)); // if LAYOUT_EVENT_HAS_PANES = no: assert NeedsResync instead
    assert_eq!(v.layout.unwrap().panes[0].rect.width, 50);
}
#[test] fn state_change_seq_read_from_agents() { /* fixture agent with state_change_seq 7 → pane.state_change_seq == 7 */ }
#[test] fn head_file_for_main_and_linked_worktree() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("main/.git")).unwrap();
    std::fs::create_dir_all(d.path().join("wt")).unwrap();
    std::fs::write(d.path().join("wt/.git"), format!("gitdir: {}\n", d.path().join("main/.git/worktrees/wt").display())).unwrap();
    assert_eq!(head_file(&d.path().join("main")), Some(d.path().join("main/.git/HEAD")));
    assert_eq!(head_file(&d.path().join("wt")), Some(d.path().join("main/.git/worktrees/wt/HEAD")));
}
#[tokio::test] async fn branch_and_dirty_on_temp_repo() { /* git init -b main; commit; current_branch == Some("main"); is_dirty false; tulis file → true */ }
#[test] fn watcher_reports_change_once_per_burst() { /* tulis file 5x dalam 50 ms → on_change dipanggil 1x dalam 500 ms */ }
```

- [ ] **Step 2: Jalankan, gagal**

Run: `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib -- persist:: registry:: model:: git:: watch::`
Expected: FAIL (field/fungsi belum ada).

- [ ] **Step 3: Implementasi** sesuai Interfaces. Tambah dependensi: `notify = "8.2.0"`, `tauri-plugin-opener = "2.5.0"`, `tauri-plugin-clipboard-manager = "2.3.0"`; frontend `pnpm add @tauri-apps/plugin-opener@2.5.0 @tauri-apps/plugin-clipboard-manager@2.3.0` (lewat `heavy`). Perbarui `src/lib/fixtures/view_large.json` dengan `UPDATE_VIEW_FIXTURE=1` (cek tetap anonim: tidak ada label/path asli).
- [ ] **Step 4: Jalankan, lulus** — perintah Step 2 → PASS; `heavy pnpm exec vitest run src/lib` → PASS (fixture baru).
- [ ] **Step 5: Commit**

```bash
git add src-tauri src/lib && git commit -m "feat: layout in view, prefs, git branch and HEAD watch, wider herdr allowlist"
```

---

### Task 3: Logika murni — menu, rename, warna, urutan panel

**Files:**
- Create: `src/lib/menus.ts`, `src/lib/menus.test.ts`, `src/lib/rename.ts`, `src/lib/rename.test.ts`, `src/lib/colors.ts`, `src/lib/colors.test.ts`, `src/lib/panels.ts`, `src/lib/panels.test.ts`

**Interfaces:**
- `menus.ts`:
  - `export type MenuItem = { id: string; label: string; icon?: IconSvgObject; shortcut?: string; disabled?: boolean; danger?: boolean; children?: MenuItem[] } | { id: 'sep' }`
  - `export type MenuModel = { header?: { title: string; sub?: string }; items: MenuItem[] }`
  - `export function spaceMenu(ws: Workspace, ctx: { branch: string | null; favorite: boolean; colorIndex: number | null }): MenuModel` — header = nama space + branch; item: `rename` ("Rename…", `F2`), `color` ("Warna" ▸ 8 warna + "Tanpa warna"), `newTab` ("Tab baru di space ini"), `queue` ("Tambahkan ke antrian…", `disabled` sampai Plan 2c), `copyPath`, `openFolder`, `favorite`/`unfavorite`, `close` ("Tutup space", danger), `removeWorktree` ("Hapus worktree…", danger, **hanya** bila `ws.worktree?.isLinkedWorktree`).
  - `export function groupMenu(g: SpaceGroup, ctx: { collapsed: boolean; colorIndex: number | null }): MenuModel` — `toggle` ("Tutup grup"/"Buka grup"), `color` (hanya grup repo, bukan "Space lain"), `newWorktree` ("Worktree baru…", hanya grup repo).
  - `export function sessionTabMenu(name: string, ctx: { running: boolean; favorite: boolean }): MenuModel` — `favorite`/`unfavorite`, `closeTab` ("Tutup tab"), `stop` ("Stop session…", hanya running, danger). Tidak ada rename (herdr tidak punya).
  - `export function herdrTabMenu(tab: Tab): MenuModel` — `rename` ("Rename…"), `newTab` ("Tab baru"), `saveLayout` ("Simpan layout ini…"), `close` ("Tutup tab", danger).
  - `export function paneMenu(pane: Pane, ctx: { tabs: Tab[]; workspaces: Workspace[]; layouts: { presets: string[]; saved: string[] } }): MenuModel` — `splitRight` ("Split ke kanan"), `splitDown` ("Split ke bawah"), `zoom` ("Zoom"), `rename` ("Rename pane…"), `move` ("Pindah ke" ▸ tab lain di space ini / "Tab baru" / "Space baru"), `layout` ("Layout" ▸ preset + tersimpan + "Simpan layout ini…"), `copyScreen` ("Salin isi layar"), `paste` ("Tempel"), `close` ("Tutup pane", danger).
- `rename.ts`:
  - `export function renameParams(kind: 'workspace' | 'tab' | 'pane', id: string, input: string): Record<string, unknown>` — trim; kosong → label reset sesuai `PANE_RENAME_RESET` (Task 1); key id: `workspace_id` / `tab_id` / `pane_id`.
  - `export function renameKey(e: Pick<KeyboardEvent, 'key' | 'shiftKey'>): 'commit' | 'cancel' | null` — Enter → commit, Esc → cancel.
- `colors.ts`:
  - `export const SPACE_COLORS: readonly { name: string; token: string }[]` — 8 warna, nama Indonesia ("Merah", "Oranye", "Kuning", "Hijau", "Toska", "Biru", "Ungu", "Merah muda"), token CSS `--space-c0..c7` di `theme.css` (kontras ≥ 3:1 terhadap `#1a201d`).
  - `export function colorKey(session: string, ws: Workspace): string` — repo → `repo:<repoKey>`, non-git → `ws:<session>:<id>`.
  - `export function colorOf(colors: Record<string, number>, session: string, ws: Workspace): number | null`.
- `panels.ts`:
  - `export type PanelId = 'sidebar' | 'terminal' | 'viewer' | 'tree'`
  - `export function panelOrder(mirrored: boolean): PanelId[]` — `false` → `['sidebar','terminal','viewer','tree']`, `true` → `['tree','viewer','terminal','sidebar']`.
  - `export function sidebarEdge(mirrored: boolean): 'left' | 'right'`.

- [ ] **Step 1: Test gagal**

```ts
test('remove worktree only for linked worktrees', () => {
  const ids = (m: MenuModel) => m.items.flatMap(i => ('children' in i && i.children ? [i.id, ...i.children.map(c => c.id)] : [i.id]));
  expect(ids(spaceMenu(wsLinked, { branch: 'fix-x', favorite: false, colorIndex: null }))).toContain('removeWorktree');
  expect(ids(spaceMenu(wsMain, { branch: 'main', favorite: false, colorIndex: null }))).not.toContain('removeWorktree');
  expect(spaceMenu(wsLinked, { branch: 'fix-x', favorite: false, colorIndex: null }).header).toEqual({ title: 'fix-task-1-x', sub: 'fix-x' });
});
test('session tab menu has no rename and stop only when running', () => {
  expect(sessionTabMenu('a', { running: false, favorite: false }).items.map(i => i.id)).not.toContain('stop');
  expect(sessionTabMenu('a', { running: true, favorite: true }).items.map(i => i.id)).toEqual(expect.arrayContaining(['unfavorite', 'stop', 'closeTab']));
  expect(sessionTabMenu('a', { running: true, favorite: false }).items.map(i => i.id)).not.toContain('rename');
});
test('group menu: Space lain has no color nor new worktree', () => {
  expect(groupMenu(otherGroup, { collapsed: false, colorIndex: null }).items.map(i => i.id)).toEqual(['toggle']);
});
test('rename params', () => {
  expect(renameParams('tab', 't1', '  build  ')).toEqual({ tab_id: 't1', label: 'build' });
  expect(renameParams('pane', 'p1', '   ')).toEqual({ pane_id: 'p1', label: RESET_LABEL });
});
test('color key per repo or per non-git space', () => {
  expect(colorKey('s', wsLinked)).toBe('repo:' + wsLinked.worktree!.repoKey);
  expect(colorKey('s', wsPlain)).toBe('ws:s:' + wsPlain.id);
});
test('panel order mirrors', () => {
  expect(panelOrder(false)).toEqual(['sidebar', 'terminal', 'viewer', 'tree']);
  expect(panelOrder(true)).toEqual(['tree', 'viewer', 'terminal', 'sidebar']);
});
```

- [ ] **Step 2: Gagal** — `heavy pnpm exec vitest run src/lib/menus.test.ts src/lib/rename.test.ts src/lib/colors.test.ts src/lib/panels.test.ts` → FAIL.
- [ ] **Step 3: Implementasi** sesuai Interfaces (fungsi murni, tanpa import Svelte/Tauri; `IconSvgObject` dari `@hugeicons/core-free-icons`).
- [ ] **Step 4: Lulus** → PASS.
- [ ] **Step 5: Commit** — `git add src/lib && git commit -m "feat: menu models, rename params, space colors, panel order"`

---

### Task 4: Logika murni — hit-test pane + passthrough klik kanan

**Files:**
- Create: `src/lib/hittest.ts`, `src/lib/hittest.test.ts`

**Interfaces:**
- Consumes: `Crop` (`src/lib/crop.ts`), `TabLayout` (Task 2), `LAYOUT_COORDS` (Task 1).
- Produces:
  - `export function cellAt(px: number, py: number, cell: { w: number; h: number }, crop: Crop): { col: number; row: number }` — piksel relatif `.host` → sel PTY 0-based (`floor(px/w) + crop.left`, `floor(py/h) + crop.top`).
  - `export function paneAt(layout: TabLayout, col: number, row: number): string | null` — `rect` berisi `(col,row)` (setengah terbuka: `x ≤ col < x+width`); border/area luar → `null`.
  - `export function relayout(layout: TabLayout, area: Rect): TabLayout` — hanya dipakai bila `LAYOUT_COORDS` ≠ milik client GUI: hitung ulang rect tiap pane dari `splits[].ratio` terhadap `area` GUI (pembagian dibulatkan ke bawah, 1 sel border antar pane seperti herdr; aturan pembulatan dari Task 1).
  - `export function sgrRightClick(col: number, row: number): string` — `\x1b[<2;<col+1>;<row+1>M\x1b[<2;<col+1>;<row+1>m` (press + release, koordinat 1-based PTY). Dipakai untuk Shift+klik kanan passthrough, karena xterm.js tidak mengirim laporan mouse saat Shift ditekan.

- [ ] **Step 1: Test gagal**

```ts
const L: TabLayout = { tabId: 't', workspaceId: 'w', zoomed: false, area: { x: 36, y: 1, width: 101, height: 40 },
  panes: [{ paneId: 'a', focused: true, rect: { x: 36, y: 1, width: 50, height: 40 } }, { paneId: 'b', focused: false, rect: { x: 87, y: 1, width: 50, height: 40 } }],
  splits: [{ id: 's', direction: 'right', ratio: 0.5, rect: { x: 36, y: 1, width: 101, height: 40 } }] };
test('pixel to pane through the crop', () => {
  const crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
  const c = cellAt(10 * 8 + 3, 5 * 17 + 2, { w: 8, h: 17 }, crop);
  expect(c).toEqual({ col: 46, row: 6 });
  expect(paneAt(L, c.col, c.row)).toBe('a');
  expect(paneAt(L, 86, 6)).toBeNull(); // border column
  expect(paneAt(L, 87, 6)).toBe('b');
});
test('relayout splits area by ratio', () => {
  const r = relayout(L, { x: 0, y: 0, width: 201, height: 60 });
  expect(r.panes.map(p => p.rect.width)).toEqual([100, 100]);
  expect(r.panes[1].rect.x).toBe(101);
});
test('sgr right click is 1-based press and release', () => {
  expect(sgrRightClick(46, 6)).toBe('\x1b[<2;47;7M\x1b[<2;47;7m');
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/hittest.test.ts`.
- [ ] **Step 5: Commit** — `git add src/lib && git commit -m "feat: pane hit-test and right-click passthrough sequence"`

---

### Task 5: Komponen menu + konfirmasi + rename; menu space, grup, tab session, tab herdr

**Files:**
- Create: `src/components/ContextMenu.svelte`, `src/components/ConfirmDialog.svelte`, `src/components/InlineRename.svelte`, `src/components/Toast.svelte`, `src/lib/menu-store.ts`, `src/lib/toast.ts`
- Modify: `src/components/SpaceItem.svelte`, `src/components/SpaceGroup.svelte`, `src/components/SessionTabs.svelte`, `src/components/HerdrTabBar.svelte`, `src/components/Sidebar.svelte`, `src/App.svelte`

**Interfaces:**
- Consumes: Task 2 (`gitBranch`, `gitDirty`, `updatePrefs`, opener/clipboard plugin), Task 3 (menu model, `renameParams`, `renameKey`, `colorKey`).
- Produces:
  - `menu-store.ts`: `export function openMenu(model: MenuModel, at: { x: number; y: number }, onPick: (id: string) => void): void`, `export function closeMenu(): void`. Satu menu terbuka pada satu waktu.
  - `ContextMenu.svelte`: `role="menu"`, item `role="menuitem"`, submenu ▸ (ikon `ArrowRight01Icon`) terbuka di kanan/kiri sesuai ruang; panah atas/bawah, Enter, Esc, panah kanan/kiri untuk submenu; posisi dijepit ke viewport; teks item wrap (tanpa ellipsis); klik di luar / `blur` window menutup.
  - `ConfirmDialog.svelte`: props `{ title: string; body: string; detail?: string; confirmLabel: string; danger?: boolean; checkbox?: { label: string; checked: boolean } }`, event `confirm(checked: boolean)` / `cancel`; fokus awal di tombol batal; Esc batal.
  - `InlineRename.svelte`: props `{ value: string; sub?: string; onCommit: (v: string) => Promise<void>; onCancel: () => void }` — Enter simpan, Esc batal, blur simpan; gagal → kembali ke nilai lama + `toast(errorText(e))`.
  - `toast.ts`: `export function toast(text: string, action?: { label: string; run: () => void }): void` (hilang setelah 4 s; `role="status"`).
- Perilaku:
  - Space: klik kanan → `spaceMenu`; dua kali klik / `F2` (saat item space fokus) / menu Rename → `InlineRename` di tempat label, `sub` = basename `checkoutPath` (nama folder tetap terlihat). Commit → `workspace.rename`.
  - Warna → `updatePrefs({ colors })`. Tab baru di space ini → `tab.create { workspace_id, focus: true }`. Salin path → clipboard `checkoutPath` atau cwd pane fokus space + `toast("Path disalin")`. Buka folder → opener `openPath(path)`. Favoritkan → Task 10.
  - Tutup space: ada pane `working` di space → `ConfirmDialog` ("Tutup space <nama>?", "<n> agent masih bekerja. Agent di space ini akan berhenti."); tanpa agent working → langsung `workspace.close`.
  - Hapus worktree…: `gitDirty(checkoutPath)`; dialog berisi path lengkap, peringatan "Ada perubahan yang belum di-commit. Perubahan itu akan hilang." bila dirty, checkbox "Paksa hapus (force)" (default mati) → `worktree.remove { workspace_id, force: checked }`; error API → toast.
  - Header grup: `groupMenu`; toggle memakai fungsi collapse Plan 1; Worktree baru… membuka `WorktreeForm` dengan `workspace_id` = checkout utama grup (atau worktree pertama bila tidak ada).
  - Tab session: `sessionTabMenu`; Stop session… → dialog "Stop session <nama>?" ("Semua agent di session ini akan berhenti.") → `stopSession`.
  - Tab herdr: dua kali klik / Rename → `InlineRename` di label (nomor tab tetap tampil) → `tab.rename`; Tutup tab → konfirmasi bila ada agent `working` di tab → `tab.close`; Simpan layout ini… → Task 8.

- [ ] **Step 1: Test gagal** — tambah ke `src/lib/menus.test.ts` (logika yang menentukan dialog):

```ts
test('close space asks only when an agent is working', () => {
  expect(closeSpaceNeedsConfirm(view, wsWithWorking.id)).toEqual({ working: 1 });
  expect(closeSpaceNeedsConfirm(view, wsIdle.id)).toBeNull();
});
```
dengan `export function closeSpaceNeedsConfirm(view: SessionView, workspaceId: string): { working: number } | null` dan `export function closeTabNeedsConfirm(view: SessionView, tabId: string): { working: number } | null` di `menus.ts`.

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** (fungsi + komponen + wiring) → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib`, lalu `heavy pnpm build` (tanpa warning Svelte a11y baru).
- [ ] **Step 5: Verifikasi manual** (`heavy pnpm tauri dev`, session uji `hs-p2a`): rename space lewat F2, dua kali klik, menu; kosongkan → nama otomatis; matikan socket (stop session dari terminal) lalu rename → nama lama kembali + toast. Hapus worktree dengan file belum di-commit → peringatan tampil, tanpa centang → herdr menolak/aman. Stop session → `herdr session list` menunjukkan `stopped`. Menu bisa dioperasikan penuh dengan keyboard.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: context menus, confirmations and inline rename for spaces, groups, session and herdr tabs"`

---

### Task 6: Klik kanan pane — menu GUI, popover rename pane, passthrough

**Files:**
- Create: `src/components/PaneMenuLayer.svelte`, `src/components/PaneRenamePopover.svelte`
- Modify: `src/components/TerminalHost.svelte`

**Interfaces:**
- Consumes: `cellAt`, `paneAt`, `relayout`, `sgrRightClick` (Task 4); `paneMenu` (Task 3); `openMenu` (Task 5); `view.layout` (Task 2).
- Produces (perilaku):
  - Listener `contextmenu` + `mousedown` (button 2) di `.host` fase **capture**, `preventDefault` + `stopPropagation` sebelum xterm.js mengirim laporan mouse ke PTY. Tanpa Shift: hit-test → bila pane ketemu: `pane.focus { pane_id }`, lalu `openMenu(paneMenu(...))` di posisi kursor. Di luar pane (border, area ter-crop) → tidak ada menu.
  - Shift + klik kanan: tidak ada menu; `ptyWrite(name, sgrRightClick(col,row))` bila mode mouse PTY aktif (xterm `term.modes.mouseTrackingMode !== 'none'`), selain itu diabaikan.
  - Aksi: Split ke kanan/bawah → `pane.split { target_pane_id, direction: 'right'|'down', focus: true }`; Zoom → `pane.zoom { pane_id, mode: 'toggle' }`; Rename pane… → `PaneRenamePopover` di atas rect pane (posisi dari rect × ukuran sel − crop) → `pane.rename`; Pindah ke ▸ tab X → `pane.move { pane_id, destination: { type: 'tab', tab_id, split: 'right' } }`, Tab baru → `{ type: 'new_tab', workspace_id }`, Space baru → `{ type: 'new_workspace' }`; Salin isi layar → `pane.read { pane_id, source: 'visible', format: 'text' }` → clipboard + toast "Isi layar disalin"; Tempel → clipboard → `ptyWrite` dibungkus bracketed paste `\x1b[200~…\x1b[201~` bila mode bracketed paste xterm aktif (`term.modes.bracketedPasteMode`); Tutup pane → konfirmasi bila agent `working` → `pane.close`.
  - Layout ▸ → Task 8.

- [ ] **Step 1: Test gagal** — `src/lib/hittest.test.ts` tambah:

```ts
test('pane rect to popover position subtracts crop', () => {
  expect(rectToPx({ x: 87, y: 1, width: 50, height: 40 }, { w: 8, h: 17 }, { left: 36, top: 1 } as Crop)).toEqual({ left: 408, top: 0, width: 400, height: 680 });
});
```
dengan `export function rectToPx(r: Rect, cell: { w: number; h: number }, crop: Crop): { left: number; top: number; width: number; height: number }`.

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** (`heavy pnpm exec vitest run src/lib/hittest.test.ts`).
- [ ] **Step 5: Verifikasi manual** — session dengan 3 pane: klik kanan tiap pane → pane itu fokus + menu GUI; tidak ada menu TUI; klik kanan di border → tidak ada apa-apa; Shift+klik kanan di `htop`/`mc` yang membaca mouse → program menerima klik kanan; split/zoom/rename/pindah/salin/tempel/tutup bekerja; ulangi dengan TUI terminal biasa ter-attach di ukuran lain (spike 5).
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: GUI right-click menu on panes with hit-test and shift passthrough"`

---

### Task 7: Seen/unread + navigasi agent

**Files:**
- Create: `src/lib/seen.ts`, `src/lib/seen.test.ts`
- Modify: `src/lib/shortcuts.ts`, `src/lib/shortcuts.test.ts`, `src/components/SpaceItem.svelte`, `src/components/HerdrTabBar.svelte`, `src/components/AgentList.svelte`, `src/components/SessionTabs.svelte`, `src/App.svelte`, `src/theme.css`

**Interfaces:**
- Consumes: `Pane.stateChangeSeq`, `Persisted.seen` (Task 2), `SEEN_SOURCE` (Task 1).
- Produces:
  - `export type SeenMap = Record<string, Record<string, number>>`
  - `export function baseline(views: SessionView[], seen: SeenMap): SeenMap` — pane agent yang belum punya entri → entri = `stateChangeSeq` sekarang (agent lama tidak muncul sebagai belum dilihat saat app start).
  - `export function isUnseen(pane: Pane, seenSeq: number | undefined): boolean` — `true` bila `agentStatus ∈ {done, blocked, idle}`, `pane.agent != null`, dan `pane.stateChangeSeq > (seenSeq ?? Infinity)`. (`idle` hanya terhitung karena seq naik saat transisi dari `working`.) Bila `SEEN_SOURCE = server`: gunakan field server dan fungsi ini menjadi adaptor.
  - `export function markSeen(seen: SeenMap, session: string, pane: Pane): SeenMap` (immutable).
  - `export function visiblePanes(view: SessionView, active: boolean, windowFocused: boolean): string[]` — pane di `focusedTabId` saat tab session aktif dan window fokus; zoom → hanya pane fokus.
  - `export type AgentRef = { session: string; workspaceId: string; paneId: string }`
  - `export function agentOrder(views: SessionView[], seen: SeenMap): AgentRef[]` — belum dilihat dulu, lalu `blocked`, lalu sisanya; di dalam kelompok: urutan tab session, lalu urutan server.
  - `export function stepAgent(order: AgentRef[], current: AgentRef | null, delta: 1 | -1): AgentRef | null` (berputar).
  - `shortcuts.ts`: `Action` + `{ kind: 'nextAgent' } | { kind: 'prevAgent' }` pada `BracketRight` / `BracketLeft`.
  - UI: titik `done` dan semua status belum dilihat → cincin (`.dot.unseen`, ring 2 px) di item space, tab herdr, tab session (agregat), Agent list; tooltip "<status> · belum dilihat". Timer: pane di `visiblePanes` selama ≥1000 ms tanpa terputus → `markSeen` + `updatePrefs({ seen })` (debounce).

- [ ] **Step 1: Test gagal**

```ts
test('baseline hides old changes, new change shows', () => {
  const s0 = baseline([viewWith(pane('p1', 'done', 4))], {});
  expect(isUnseen(pane('p1', 'done', 4), s0.s.p1)).toBe(false);
  expect(isUnseen(pane('p1', 'done', 5), s0.s.p1)).toBe(true);
  expect(isUnseen(pane('p1', 'working', 6), s0.s.p1)).toBe(false);
});
test('order: unseen, then blocked, then rest; step wraps', () => {
  const o = agentOrder([viewWith(pane('a', 'working', 1), pane('b', 'blocked', 1), pane('c', 'done', 9))], { s: { a: 1, b: 1, c: 1 } });
  expect(o.map(r => r.paneId)).toEqual(['c', 'b', 'a']);
  expect(stepAgent(o, o[2], 1)!.paneId).toBe('c');
  expect(stepAgent(o, null, -1)!.paneId).toBe('a');
});
test('visible panes only on active session, focused tab, focused window', () => {
  expect(visiblePanes(v2tabs, true, true)).toEqual(['p1', 'p2']);
  expect(visiblePanes(v2tabs, false, true)).toEqual([]);
  expect(visiblePanes(v2tabs, true, false)).toEqual([]);
});
test('ctrl+shift+] and [', () => {
  expect(matchShortcut(k('}', 'BracketRight'), 'other')).toEqual({ kind: 'nextAgent' });
  expect(matchShortcut(k('{', 'BracketLeft'), 'other')).toEqual({ kind: 'prevAgent' });
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/seen.test.ts src/lib/shortcuts.test.ts`.
- [ ] **Step 5: Verifikasi manual** — agent selesai di space lain → cincin muncul di item space + tab session; buka space itu → cincin hilang setelah ±1 s; restart app → status seen tetap; `Ctrl+Shift+]` berpindah ke agent belum dilihat dulu (lintas session), `Ctrl+Shift+A` tetap ke `blocked` berikutnya.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: seen/unread agent markers and next/prev agent navigation"`

---

### Task 8: Preset layout + simpan layout

**Files:**
- Create: `src/lib/layouts.ts`, `src/lib/layouts.test.ts`, `src/components/SaveLayoutDialog.svelte`
- Modify: `src/components/PaneMenuLayer.svelte`, `src/components/HerdrTabBar.svelte`

**Interfaces:**
- `export type LayoutNode = { type: 'pane'; pane_id?: string | null; cwd?: string | null; label?: string | null } | { type: 'split'; direction: 'right' | 'down'; ratio: number; first: LayoutNode; second: LayoutNode }` (bentuk wire herdr, snake_case).
- `export const PRESETS: readonly { id: string; label: string; build: () => LayoutNode }[]` — `cols2` "2 kolom", `main2` "1 besar + 2 kecil kanan" (right 0.6, kanan down 0.5), `cols3` "3 kolom" (right 0.333 → right 0.5), `grid4` "2×2".
- `export function leafCount(n: LayoutNode): number`
- `export function fillPanes(root: LayoutNode, paneIds: string[], cwd: string | null): LayoutNode` — leaf ke-i diberi `pane_id = paneIds[i]` (pane yang ada dipertahankan, urutan = urutan pane di tab); leaf sisa → pane baru dengan `cwd`. Preset dengan leaf lebih sedikit dari jumlah pane di tab dinonaktifkan di menu (keterangan "tab punya <n> pane"), supaya tidak ada pane yang ditutup diam-diam.
- `export function stripPaneIds(root: LayoutNode): LayoutNode` — untuk "Simpan layout ini…" (`layout.export { tab_id }` → `result.layout.root` sesuai skema `LayoutDescription`).
- Apply = `herdrCall(name, 'layout.apply', { workspace_id, tab_id, root, focus: true })`.
- `SaveLayoutDialog.svelte`: input nama (wajib, unik; nama sama → "Ganti layout <nama>?"), simpan ke `Persisted.layouts`. Layout tersimpan juga punya item "Hapus" di submenu.

- [ ] **Step 1: Test gagal**

```ts
test('presets have the right leaf counts', () => {
  expect(PRESETS.map(p => [p.id, leafCount(p.build())])).toEqual([['cols2', 2], ['main2', 3], ['cols3', 3], ['grid4', 4]]);
});
test('fill keeps existing panes in order and adds new ones with cwd', () => {
  const r = fillPanes(PRESETS[3].build(), ['p1', 'p2'], '/w');
  expect(leaves(r).map(l => l.pane_id ?? `new:${l.cwd}`)).toEqual(['p1', 'p2', 'new:/w', 'new:/w']);
});
test('strip removes pane ids recursively', () => {
  expect(JSON.stringify(stripPaneIds(fillPanes(PRESETS[0].build(), ['a', 'b'], null)))).not.toContain('pane_id":"');
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/layouts.test.ts`.
- [ ] **Step 5: Verifikasi manual** — tab 1 pane → "2×2" → 4 pane, pane lama tetap berisi proses yang sama; simpan sebagai "review", tutup app, terapkan "review" di tab lain → bentuk sama.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: preset and saved pane layouts"`

---

### Task 9: Command palette

**Files:**
- Create: `src/lib/palette.ts`, `src/lib/palette.test.ts`, `src/components/CommandPalette.svelte`
- Modify: `src/lib/shortcuts.ts`, `src/lib/shortcuts.test.ts`, `src/App.svelte`

**Interfaces:**
- `export function fuzzyScore(query: string, text: string): number | null` — subsequence case-insensitive; bonus awal kata / setelah `-`, `/`, spasi, berurutan; `null` bila tidak cocok. Dipakai ulang Plan 2b (cari file).
- `export type PaletteItem = { id: string; kind: 'space' | 'agent' | 'session' | 'tab' | 'action'; title: string; sub?: string; run: () => void | Promise<void> }`
- `export function buildItems(ctx: PaletteCtx): PaletteItem[]` — space semua session terbuka (`session › space`), agent (deskripsi utuh), session (tab), tab herdr space aktif, aksi: "Space baru", "Worktree baru…", "Tab baru", "Split ke kanan", "Split ke bawah", "Zoom pane", "Tutup pane", "Terapkan layout: <nama>" per preset/tersimpan, "Stop session…", "Tukar sisi layout", "Tampil/sembunyikan sidebar". Plan 2b/2c menambah item lewat `PaletteCtx.extra: PaletteItem[]`.
- `export function rankItems(items: PaletteItem[], query: string, limit = 50): PaletteItem[]` — query kosong: space dan agent dulu, lalu aksi; dengan query: urut skor, seri → space/agent sebelum aksi.
- `shortcuts.ts`: `{ kind: 'palette' }` pada `KeyP`.
- `CommandPalette.svelte`: modal `role="dialog"` + `role="combobox"`/`listbox`; panah atas/bawah, Enter, Esc; judul hasil wrap (tidak dipotong); kosong → "Tidak ada yang cocok".

- [ ] **Step 1: Test gagal**

```ts
test('fuzzy prefers word starts', () => {
  expect(fuzzyScore('tk1', 'fix-task-1-attachments')).not.toBeNull();
  expect(fuzzyScore('xyz', 'fix-task-1')).toBeNull();
  expect(fuzzyScore('fa', 'fix-as')!).toBeGreaterThan(fuzzyScore('fa', 'xfxa')!);
});
test('spaces and agents rank above actions', () => {
  const r = rankItems(items, 'split');
  expect(r[0].kind).toBe('space'); // a space named "split-view" beats the "Split ke kanan" action on equal score
});
test('150 spaces ranked under 10ms', () => {
  const t = performance.now(); rankItems(buildItems(ctxLarge), 'as-28'); expect(performance.now() - t).toBeLessThan(10);
});
test('ctrl+shift+p opens palette', () => { expect(matchShortcut(k('P', 'KeyP'), 'other')).toEqual({ kind: 'palette' }); });
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/palette.test.ts src/lib/shortcuts.test.ts`.
- [ ] **Step 5: Commit** — `git add src && git commit -m "feat: command palette"`

---

### Task 10: Warna space + branch git + favorit

**Files:**
- Create: `src/lib/favorites.ts`, `src/lib/favorites.test.ts`, `src/components/FavoritesList.svelte`
- Modify: `src/components/SpaceItem.svelte`, `src/components/SpaceGroup.svelte`, `src/components/Sidebar.svelte`, `src/components/NewSessionPanel.svelte`, `src/components/SessionTabs.svelte`, `src/lib/stores.ts`, `src/App.svelte`, `src/theme.css`

**Interfaces:**
- Warna: strip 3 px di kiri header grup + titik kecil sebelum nama item space, dari `colorOf` (Task 3). Tanpa warna → tidak ada strip.
- Branch: store `branches: Record<string /*checkoutPath*/, string | null>`; isi lewat `gitBranch` saat space difokus dan saat item worktree pertama kali dirender (batch, maks 8 permintaan paralel); `watchHeads(path semua worktree session aktif)`; `onBranchChanged` memperbarui store. Baris kecil di item space worktree: ikon `GitBranchIcon` + nama branch (wrap). Branch juga masuk header menu space (Task 5) dan filter cari space (tambahkan ke `filterGroups`, test di `search.test.ts`).
- `favorites.ts`:
  - `export type FavRow = { session: string; workspaceId: string; label: string; status: AgentStatus | null; open: boolean }`
  - `export function favoriteRows(favs: FavSpace[], views: Record<string, SessionView>, openTabs: string[]): FavRow[]` — session terbuka tapi `workspaceId` sudah tidak ada → baris dibuang (dan `pruneFavorites` menghapusnya dari prefs); session tidak terbuka → `open: false` (tampil redup), label dari `FavSpace.label`.
  - `export function pruneFavorites(favs: FavSpace[], views: Record<string, SessionView>): FavSpace[]`
  - `export function toggleFavorite(favs: FavSpace[], session: string, ws: Workspace): FavSpace[]`
  - `export function sortSessionsForPanel(list: SessionInfo[], favs: FavSession[]): SessionInfo[]` — favorit di atas.
  - `export function autoOpenSessions(favs: FavSession[], list: SessionInfo[], openTabs: string[]): string[]`.
- UI: bagian "Favorit" paling atas sidebar (disembunyikan bila kosong): nama space, `session › space`, titik status; klik → `openTab(session)` (buka dulu bila belum) lalu `workspace.focus`. Ikon bintang (`StarIcon`) muncul saat hover/fokus item space, `aria-pressed`. Tab session: menu "Favoritkan". Panel `+ Session`: bintang per baris + checkbox "Buka otomatis saat app start" untuk session favorit; startup membuka `autoOpenSessions` setelah `restore`.

- [ ] **Step 1: Test gagal**

```ts
test('closed space drops out of favorites; unopened session is dimmed', () => {
  const favs = [{ session: 'a', workspaceId: 'w1', label: 'one' }, { session: 'a', workspaceId: 'gone', label: 'x' }, { session: 'b', workspaceId: 'w9', label: 'nine' }];
  const rows = favoriteRows(favs, { a: viewWith(ws('w1')) }, ['a']);
  expect(rows.map(r => [r.workspaceId, r.open])).toEqual([['w1', true], ['w9', false]]);
  expect(pruneFavorites(favs, { a: viewWith(ws('w1')) }).map(f => f.workspaceId)).toEqual(['w1', 'w9']);
});
test('favorite sessions on top and auto-open only favorites flagged and not open', () => {
  expect(sortSessionsForPanel([s('x'), s('y')], [{ name: 'y', autoOpen: false }]).map(s => s.name)).toEqual(['y', 'x']);
  expect(autoOpenSessions([{ name: 'y', autoOpen: true }, { name: 'z', autoOpen: true }], [s('y'), s('z')], ['z'])).toEqual(['y']);
});
test('search matches branch name', () => { /* filterGroups dengan branches {path: 'feat/p1-foundation'} cocok untuk "p1-found" */ });
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/favorites.test.ts src/lib/search.test.ts`.
- [ ] **Step 5: Verifikasi manual** — `git checkout -b x` di worktree dari terminal → nama branch di sidebar berganti tanpa klik; warna repo tampil di header + semua item grup; favoritkan space di session A, tutup tab A → baris redup, klik → A terbuka dan space fokus; tutup space itu dari TUI → hilang dari Favorit.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: space colors, git branch line, favorite spaces and sessions"`

---

### Task 11: Tukar sisi layout (cermin)

**Files:**
- Modify: `src/App.svelte`, `src/components/SessionTabs.svelte`, `src/components/Sidebar.svelte`, `src/lib/shortcuts.ts`, `src/lib/shortcuts.test.ts`, `src-tauri/src/app/tray.rs`

**Interfaces:**
- Consumes: `panelOrder`, `sidebarEdge` (Task 3), `Persisted.mirrored` (Task 2).
- Produces:
  - `shortcuts.ts`: `{ kind: 'mirrorLayout' }` pada `KeyL`.
  - Layout utama dirender sebagai flex dengan urutan `panelOrder(mirrored)`; slot `viewer` dan `tree` kosong sampai Plan 2b. Handle resize sidebar pindah ke sisi dalam; strip sidebar tertutup (22 px) ikut `sidebarEdge`. Tombol buka/tutup sidebar di bar tab session pindah ke ujung sisi sidebar (kanan saat cermin).
  - Tray: item "Tukar sisi" → event `mirror-layout` ke window. Palette: "Tukar sisi layout" (Task 9). Semua pemicu memanggil `updatePrefs({ mirrored: !mirrored })`.
  - Field `mirrored` disimpan global di Plan 2a; Plan 3 memindahkannya ke data per window.

- [ ] **Step 1: Test gagal**

```ts
test('ctrl+shift+l mirrors layout', () => { expect(matchShortcut(k('L', 'KeyL'), 'other')).toEqual({ kind: 'mirrorLayout' }); });
test('sidebar edge follows mirror', () => { expect(sidebarEdge(true)).toBe('right'); expect(sidebarEdge(false)).toBe('left'); });
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/shortcuts.test.ts src/lib/panels.test.ts`; tray: `CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib app::tray`.
- [ ] **Step 5: Verifikasi manual** — `Ctrl+Shift+L` → sidebar pindah ke kanan, terminal tetap ter-crop benar (tidak ada sisa chrome TUI), resize sidebar bekerja dari sisi dalam; restart → tetap cermin; strip tertutup di kanan.
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: mirror layout swap"`

---

### Task 12: Verifikasi akhir Plan 2a

**Files:**
- Modify: `docs/manual-checklist.md` (kolom Linux / macOS / Windows untuk langkah manual Task 5–11)

- [ ] **Step 1: Seluruh test + build (berurutan, satu per satu)**

```bash
<ws>/run/heavy pnpm exec vitest run
CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib
CARGO_BUILD_JOBS=2 <ws>/run/heavy pnpm tauri build --debug --no-bundle
```
Expected: semua PASS, build OK, tanpa warning Svelte baru.

- [ ] **Step 2: Checklist manual** — jalankan Review Focus 1–5 di `work-23-nov` (hanya baca/aksi aman: rename + kembalikan, tanpa tutup/hapus) dan di session uji `hs-p2a` (aksi merusak). Catat hasil di `docs/manual-checklist.md`.
- [ ] **Step 3: Commit** — `git add docs/manual-checklist.md && git commit -m "docs: plan 2a manual checklist"`
