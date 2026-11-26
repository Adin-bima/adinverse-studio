# Herdr Shell — Plan 2b: File explorer + viewer + mention

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Panel kanan baca-saja: pohon file (paling kanan) berakar di folder space aktif, viewer di antara terminal dan pohon (kode CodeMirror 6, markdown ter-render dengan mermaid, gambar, split 2 grup, reload otomatis), path dengan elipsis tengah + klik salin, Ctrl+klik path di terminal, dan alur mention `Alt+K` → detail → `Enter` ke pane terakhir yang aktif (Kirim + isi, bracketed paste).

**Architecture:** Backend Rust memegang semua akses file: daftar folder (crate `ignore`), status git (`git status --porcelain`), baca file dengan batas 5 MB, daftar file untuk cari, dan watcher (`notify`, modul `watch.rs` dari Plan 2a) yang mengirim event `file-changed`. Setiap path dicek berada di bawah root space (tidak bisa keluar root). Frontend: aturan (elipsis path, state grup viewer, format mention, deteksi path terminal, pemetaan blok markdown → baris) berupa fungsi murni dengan test vitest; komponen CodeMirror/markdown hanya merender.

**Tech Stack:** Plan 1 + Plan 2a, ditambah Rust `ignore = "0.4.23"`; frontend `codemirror@6.0.2`, `@codemirror/state@6.5.2`, `@codemirror/view@6.38.6`, `@codemirror/language@6.11.3`, `@codemirror/language-data@6.5.1`, `@codemirror/search@6.5.11`, `@codemirror/commands@6.9.0`, `markdown-it@14.1.0` (+ dev `@types/markdown-it@14.1.2`), `markdown-it-task-lists@2.1.1`, `highlight.js@11.11.1` (blok kode di markdown), `mermaid@11.12.0` (dimuat malas lewat `import()`). **Verifikasi versi** sebelum menambah: `npm view <paket> version` untuk tiap paket dan `cargo search ignore --limit 1`; angka di atas adalah perkiraan saya — pakai versi stabil terbaru dengan mayor yang sama bila berbeda, dan pin persis (tanpa `^`).

**Spec:** `docs/superpowers/specs/2026-11-26-herdr-shell-design.md` (poin 21; poin 23 untuk urutan panel)

**Prasyarat:** Plan 2a selesai (`watch.rs`, `panelOrder`, `fuzzyScore`, `openMenu`, `toast`, `updatePrefs`, clipboard/opener plugin, `hittest.ts`, `TabLayout` di `SessionView`).

## Global Constraints

- **Lintas OS: Linux, macOS, Windows.** Path dari backend selalu absolut dan dinormalisasi (`dunce`-style: tanpa `\\?\` di Windows — pakai `std::fs::canonicalize` lalu buang prefix verbatim); frontend tidak merakit path dengan `/` untuk dikirim balik, hanya `root` + `rel` yang digabung di backend. Pemisah tampilan mengikuti OS.
- **Viewer baca-saja di v1.** Tidak ada perintah tulis/hapus/rename file di backend.
- Semua command file menerima `root` + `rel`; backend menolak `rel` absolut, `..` yang keluar root, dan symlink yang mengarah ke luar root (`"path di luar folder space"`).
- File > 5 MB: hanya 5 MB pertama + pemberitahuan "File lebih dari 5 MB, hanya 5 MB pertama yang ditampilkan".
- **Pengecualian tanpa-potong:** header panel explorer dan header tab viewer memakai **satu baris, elipsis di tengah**, bagian akhir path selalu terlihat, path lengkap di tooltip, klik = salin + toast "Path disalin". Teks **sidebar** tetap tidak pernah dipotong (aturan Plan 1).
- Shortcut GUI `Ctrl+Shift+…` / `Cmd+Shift+…` dicocokkan dengan `code`: `E` (explorer), `O` (cari file). Pengecualian dari spec, **hanya saat fokus di viewer/pohon**: `Alt+K` (mention), `Ctrl+\` / `Cmd+\` (split viewer), `Ctrl+F` (cari di CodeMirror). Tidak ada yang dicegat saat fokus di terminal.
- Markdown: `markdown-it` dengan `html: false` (HTML mentah tidak dirender), link eksternal dibuka lewat opener plugin, bukan di webview; mermaid `securityLevel: 'strict'`; gambar hanya dari dalam root (data URL dari backend).
- Mention dikirim ke pane lewat herdr API (`pane.send_text`, `pane.send_input`), bukan `pty_write` GUI, supaya pane di session/tab mana pun bisa dituju.
- Semua ikon Hugeicons (stroke rounded, 16/18 px); copy Indonesia persis spec ("Path disalin", "Render", "Sumber", "Buka di sisi lain", "Buka dengan aplikasi lain", "Sertakan isi baris", "Terkirim ke <pane>", "Buka pane", "Salin path", "Salin path relatif", "Buka di editor eksternal", "Tampilkan di file manager", "Kirim path ke pane fokus", "tampilkan file tersembunyi/diabaikan").
- `Persisted` field baru `#[serde(default)]`; struct ke frontend camelCase.
- **Keamanan memori mesin (wajib):** semua `cargo` / `pnpm` lewat `<ws>/run/heavy` dengan `CARGO_BUILD_JOBS=2`; cek `memstatus` dulu; **jangan pernah mengubah `[profile.*]` di `Cargo.toml`**; maks 2 agent paralel di worktree terpisah; tidak ada dev server/browser tambahan di luar step. Mermaid dan language-data dimuat malas agar bundle awal tidak membengkak.
- Test scoped per task; build penuh hanya di Task 11.
- Commit diakhiri `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; tidak push kecuali diminta.

## Review Focus

1. Traversal: `rel = "../../.ssh/id_rsa"`, path absolut, atau symlink keluar root → ditolak; tidak ada command yang membaca di luar root. (Task 1)
2. File yang sedang ditulis agent (log tumbuh, `.md` disimpan berkali-kali) → viewer reload tanpa lompat scroll dan tanpa membanjiri IPC (debounce). (Task 2, 6)
3. Mention: `Enter` mengetik referensi + detail lalu submit di pane tujuan yang benar (lintas tab/space/session); isi multi-baris tidak tereksekusi per baris (bracketed paste); detail kosong → tanpa submit. (Task 9)
4. Ctrl+klik path di terminal dengan beberapa pane berdampingan memakai cwd pane yang benar dan tidak membaca teks dari pane tetangga. (Task 10)
5. Folder besar (`node_modules` diabaikan, 50k file) → pohon tetap responsif, cari file < 50 ms setelah daftar dimuat. (Task 1, 4)

---

### Task 1: Backend — daftar folder, status git, baca file, daftar file

**Files:**
- Create: `src-tauri/src/fs/mod.rs`, `src-tauri/src/fs/safe.rs`, `src-tauri/src/fs/tree.rs`, `src-tauri/src/fs/read.rs`, `src-tauri/src/fs/gitstatus.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/app/commands.rs`, `src-tauri/Cargo.toml`, `src/lib/api.ts`, `src/lib/types.ts`

**Interfaces:**
- `safe.rs`: `pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, FsError>` — gabung, canonicalize, pastikan `starts_with(canonical root)`; `rel` kosong = root. `pub enum FsError { Outside, NotFound, Io(String), TooLarge }` (Serialize sebagai string Indonesia: `"path di luar folder space"`, `"file tidak ditemukan"`, …).
- `tree.rs`:
  - `pub struct Entry { pub name: String, pub rel: String, pub is_dir: bool, pub ignored: bool, pub hidden: bool, pub git: Option<GitMark> }`
  - `pub fn list_dir(root: &Path, rel: &str, show_ignored: bool, marks: &HashMap<String, GitMark>) -> Result<Vec<Entry>, FsError>` — satu level (lazy), `ignore::WalkBuilder` `max_depth(1)`, `parents(true)`, `git_ignore(!show_ignored)`, `hidden(!show_ignored)`; `.git` selalu disembunyikan; folder dulu lalu file, urut nama case-insensitive. Saat `show_ignored`, entri yang akan diabaikan diberi `ignored: true` (tampil redup).
  - `pub fn list_files(root: &Path, cap: usize) -> (Vec<String> /*rel*/, bool /*truncated*/)` — rekursif menghormati `.gitignore`, `cap` default 50_000.
- `gitstatus.rs`: `pub enum GitMark { Modified, Added, Untracked, Deleted, Renamed, Conflicted }` (serde: `"M" | "A" | "U" | "D" | "R" | "C"`); `pub fn parse_porcelain_z(out: &[u8]) -> HashMap<String, GitMark>`; `pub async fn status(root: &Path) -> HashMap<String, GitMark>` (`git -C <root> status --porcelain=v1 -z -uall`; bukan repo → kosong). Folder mendapat tanda bila ada turunan bertanda (dihitung di frontend).
- `read.rs`:
  - `pub const MAX_BYTES: u64 = 5 * 1024 * 1024`
  - `pub enum FileContent { Text { text: String, truncated: bool, size: u64 }, Image { mime: String, data_url: String, size: u64 }, Binary { size: u64 } }` (serde tag `kind`, camelCase)
  - `pub fn classify(name: &str, head: &[u8]) -> Kind` — ekstensi `png jpg jpeg gif webp svg` → Image; NUL di 8 KiB pertama atau UTF-8 tidak valid (setelah lossy > 1% pengganti) → Binary; selain itu Text.
  - `pub fn read_file(root: &Path, rel: &str) -> Result<FileContent, FsError>` — gambar > 5 MB → `Binary`.
- Command Tauri: `fs_list_dir(root, rel, show_ignored) -> Vec<Entry>`, `fs_git_status(root) -> HashMap<String, GitMark>`, `fs_read(root, rel) -> FileContent`, `fs_list_files(root) -> { files: string[], truncated: boolean }`, `fs_open_external(root, rel)` (lihat Task 10), semua `async` lewat `spawn_blocking`.
- TS: tipe `Entry`, `GitMark`, `FileContent`; wrapper `fsListDir`, `fsGitStatus`, `fsRead`, `fsListFiles`.

- [ ] **Step 1: Test gagal**

```rust
#[test] fn rejects_escape_and_absolute() {
    let d = tempfile::tempdir().unwrap(); std::fs::create_dir(d.path().join("r")).unwrap();
    let root = d.path().join("r");
    assert!(matches!(resolve(&root, "../x"), Err(FsError::Outside) | Err(FsError::NotFound)));
    std::fs::write(d.path().join("secret"), "s").unwrap();
    assert!(matches!(resolve(&root, "../secret"), Err(FsError::Outside)));
    assert!(matches!(resolve(&root, d.path().join("secret").to_str().unwrap()), Err(FsError::Outside)));
}
#[cfg(unix)] #[test] fn rejects_symlink_out_of_root() { /* r/link -> ../secret → Outside */ }
#[test] fn lists_one_level_respecting_gitignore() {
    /* git init; .gitignore "node_modules\n"; files: a.ts, node_modules/x, .env, src/b.ts
       list_dir(root,"",false) names == ["src","a.ts",".gitignore"?]  — hidden files hidden when !show_ignored
       list_dir(root,"",true) contains node_modules with ignored: true, .env with hidden: true; never ".git" */
}
#[test] fn porcelain_z_parses_marks() {
    let m = parse_porcelain_z(b" M src/a.ts\0?? new.md\0A  b.ts\0R  new.rs\0old.rs\0UU c.ts\0");
    assert_eq!(m["src/a.ts"], GitMark::Modified); assert_eq!(m["new.md"], GitMark::Untracked);
    assert_eq!(m["b.ts"], GitMark::Added); assert_eq!(m["new.rs"], GitMark::Renamed); assert_eq!(m["c.ts"], GitMark::Conflicted);
}
#[test] fn read_truncates_large_text_and_classifies() {
    /* 6 MB text → Text{truncated:true, text.len()==MAX_BYTES (cut at char boundary)}; png header → Image data:image/png;base64,…;
       bytes with NUL → Binary */
}
#[test] fn list_files_caps() { /* 30 files, cap 10 → len 10, truncated true */ }
```

- [ ] **Step 2: Gagal** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib fs::` → FAIL.
- [ ] **Step 3: Implementasi** — tambah `ignore = "0.4.23"`; base64 untuk data URL: tambahkan `base64 = "0.22.1"` (verifikasi `cargo search base64 --limit 1`). Pemotongan teks di batas karakter UTF-8.
- [ ] **Step 4: Lulus** → PASS.
- [ ] **Step 5: Commit** — `git add src-tauri src/lib && git commit -m "feat: read-only file access for the explorer (tree, git marks, read, file list)"`

---

### Task 2: Backend — watcher file dan folder

**Files:**
- Modify: `src-tauri/src/watch.rs` (Plan 2a), `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `Watcher` (Plan 2a Task 2).
- Produces:
  - Satu `Watcher` untuk explorer (terpisah dari watcher `.git/HEAD`), state di registry: `explorer_watch: Mutex<ExplorerWatch>` dengan `files: HashSet<PathBuf>` (file terbuka di viewer) dan `dirs: HashSet<PathBuf>` (folder yang sedang dibuka di pohon, non-rekursif).
  - Command: `fs_watch_set(root: String, files: Vec<String>, dirs: Vec<String>)` — `rel` → `resolve` → ganti seluruh set (path di luar root diabaikan diam-diam).
  - Event `file-changed { root, rel, kind: "modified" | "removed" }` (debounce 150 ms per path), `dir-changed { root, rel }` (frontend memuat ulang folder itu + `fs_git_status`).
  - TS: `fsWatchSet`, `onFileChanged`, `onDirChanged`.

- [ ] **Step 1: Test gagal**

```rust
#[test] fn file_change_debounced_and_removed_reported() {
    /* watch a.md; 10 writes in 100 ms → 1 "modified" within 600 ms; remove → "removed" */
}
#[test] fn set_replaces_previous_paths() { /* set {a}, then set {b}; write a → no event; write b → event */ }
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy cargo test --lib watch::` (dengan `CARGO_BUILD_JOBS=2`).
- [ ] **Step 5: Commit** — `git commit -am "feat: file and folder watch for the explorer"`

---

### Task 3: Logika murni — path, grup viewer, pohon

**Files:**
- Create: `src/lib/paths.ts`, `src/lib/paths.test.ts`, `src/lib/viewer-state.ts`, `src/lib/viewer-state.test.ts`, `src/lib/tree-state.ts`, `src/lib/tree-state.test.ts`

**Interfaces:**
- `paths.ts`:
  - `export function homeShort(path: string, home: string): string` — awalan home → `~`.
  - `export function middleEllipsis(path: string, maxChars: number): string` — muat → apa adanya; selain itu pertahankan segmen pertama dan sebanyak mungkin segmen akhir utuh: `~/.herdr/…/fix-task-2-attachments-select`; bila segmen terakhir sendiri terlalu panjang → `…` + akhir segmen itu.
  - `export function spaceRoot(ws: Workspace, view: SessionView): string | null` — `worktree.checkoutPath`, selain itu cwd pane agent di tab aktif, lalu cwd pane fokus.
  - `export function relTo(root: string, abs: string): string | null` (pemisah `/` atau `\`).
- `viewer-state.ts` (immutable; disimpan per window di memori, rasio di prefs):
  - `export type ViewerTab = { root: string; rel: string; mode: 'render' | 'source' | 'code' | 'image' | 'binary'; scroll: number; sent: [number, number][] }`
  - `export type ViewerState = { groups: { tabs: ViewerTab[]; active: number }[]; lastGroup: 0 | 1; split: 'row' | 'column'; ratio: number }`
  - `export function openFile(s: ViewerState, root: string, rel: string, group?: 0 | 1): ViewerState` — ke `group ?? lastGroup`; sudah terbuka di grup itu → aktifkan saja; mode awal `render` untuk `.md`, `code` untuk teks lain (mode gambar/biner diset setelah `fsRead`).
  - `export function openOtherSide(s: ViewerState, group: 0 | 1, index: number): ViewerState` — buat grup kedua bila belum ada (maks 2); file sama boleh di dua grup dengan scroll terpisah.
  - `export function closeTab(s: ViewerState, group: 0 | 1, index: number): ViewerState` — grup kosong → grup dihapus; tidak ada tab → viewer hilang (hanya pohon).
  - `export function toggleSplit(s: ViewerState): ViewerState` (`Ctrl+\`), `export function setRatio(s, r)` (jepit 0.2–0.8).
- `tree-state.ts`:
  - `export function dirMarks(marks: Record<string, GitMark>): Record<string, GitMark>` — folder induk mewarisi tanda (prioritas C > M > A > U > D > R).
  - `export function visibleRows(root: TreeNode, expanded: Set<string>): Row[]` — baris datar untuk render virtual (`Row = { rel; name; depth; isDir; expanded; mark?; ignored; hidden }`).

- [ ] **Step 1: Test gagal**

```ts
test('middle ellipsis keeps the tail', () => {
  const p = '~/.herdr/sessions/work-23-nov/worktrees/repo-a/fix-task-2-attachments-select';
  expect(middleEllipsis(p, 48)).toBe('~/…/repo-a/fix-task-2-attachments-select');
  expect(middleEllipsis(p, 200)).toBe(p);
  const long = middleEllipsis('/a/' + 'x'.repeat(80), 20);
  expect(long).toBe('…' + 'x'.repeat(19));
});
test('open, other side, close', () => {
  let s = openFile(EMPTY, '/r', 'README.md');
  s = openOtherSide(s, 0, 0);
  expect(s.groups).toHaveLength(2); expect(s.groups[1].tabs[0].rel).toBe('README.md');
  s = openFile(s, '/r', 'a.ts'); expect(s.groups[s.lastGroup].tabs.map(t => t.rel)).toContain('a.ts');
  s = closeTab(closeTab(s, 1, 0), 1, 0); expect(s.groups).toHaveLength(1);
});
test('max two groups', () => { expect(openOtherSide(openOtherSide(openFile(EMPTY, '/r', 'a'), 0, 0), 1, 0).groups).toHaveLength(2); });
test('folder inherits strongest mark', () => {
  expect(dirMarks({ 'src/a.ts': 'M', 'src/b.ts': 'U', 'docs/x.md': 'A' })).toMatchObject({ src: 'M', docs: 'A' });
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/paths.test.ts src/lib/viewer-state.test.ts src/lib/tree-state.test.ts`.
- [ ] **Step 5: Commit** — `git add src/lib && git commit -m "feat: path ellipsis, viewer groups and tree state logic"`

---

### Task 4: Panel kanan — pohon file, header path, cari file

**Files:**
- Create: `src/components/ExplorerPanel.svelte`, `src/components/FileTree.svelte`, `src/components/PathHeader.svelte`, `src/components/FileSearch.svelte`
- Modify: `src/App.svelte` (slot `tree`/`viewer` dari `panelOrder`), `src/components/SessionTabs.svelte` (tombol explorer), `src/lib/shortcuts.ts`, `src/lib/shortcuts.test.ts`, `src-tauri/src/app/persist.rs`, `src/lib/api.ts`

**Interfaces:**
- `Persisted` + `explorer_open: bool` (default `false`), `tree_width: u32` (default 260, min 180), `viewer_width: u32` (default 520, min 280), `show_ignored: bool` (default `false`).
- `shortcuts.ts`: `{ kind: 'toggleExplorer' }` pada `KeyE`, `{ kind: 'fileSearch' }` pada `KeyO`.
- `PathHeader.svelte`: props `{ title: string; path: string }`; satu baris; `middleEllipsis` dihitung dari lebar elemen (ukur dengan `ResizeObserver` + lebar karakter rata-rata font, lalu koreksi 1 langkah bila meluap); `title` = path lengkap; klik/Enter → clipboard + `toast("Path disalin")`; `button` dengan `aria-label="Salin path <path>"`.
- `FileTree.svelte`: render virtual (tinggi baris tetap 22 px) dari `visibleRows`; folder dimuat malas saat dibuka (`fsListDir`); tanda git berwarna (M kuning, A hijau, U hijau muda, D merah, C oranye) + huruf; toggle "tampilkan file tersembunyi/diabaikan" (ikon mata) → `show_ignored`; klik file → `openFile(lastGroup)`; panah/Enter navigasi, `role="tree"`/`treeitem` + `aria-expanded`. `fsWatchSet` dipanggil saat folder terbuka berubah.
- Root mengikuti `spaceRoot` space aktif; ganti space → pohon baru (state expand per root diingat di memori sesi).
- `FileSearch.svelte` (`Ctrl+Shift+O`): `fsListFiles(root)` sekali per root (cache, invalidasi oleh `dir-changed` root), skor `fuzzyScore` (Plan 2a), maks 50 hasil, path hasil memakai `middleEllipsis`; `truncated` → catatan "Hanya 50.000 file pertama yang dicari".
- Panel buka/tutup: tombol ikon (`SidebarRightIcon`, verifikasi nama) di ujung kanan bar tab session (kiri saat cermin), `aria-expanded`, `Ctrl+Shift+E`. Handle resize di sisi dalam tiap panel; terminal menyempit (ResizeObserver TerminalHost sudah menangani).

- [ ] **Step 1: Test gagal**

```ts
test('explorer and file search shortcuts', () => {
  expect(matchShortcut(k('E', 'KeyE'), 'other')).toEqual({ kind: 'toggleExplorer' });
  expect(matchShortcut({ ...k('O', 'KeyO'), ctrlKey: false, metaKey: true }, 'mac')).toEqual({ kind: 'fileSearch' });
});
test('50k file names ranked under 50ms', () => {
  const files = Array.from({ length: 50_000 }, (_, i) => `src/mod${i % 300}/file-${i}.ts`);
  const t = performance.now(); rankFiles(files, 'mod12file9', 50); expect(performance.now() - t).toBeLessThan(50);
});
```
dengan `export function rankFiles(files: string[], query: string, limit: number): string[]` di `src/lib/paths.ts` (memakai `fuzzyScore`, pra-saring huruf pertama untuk kecepatan).
Rust: `persisted` test — `state.json` Plan 2a tetap terbaca, default `tree_width == 260`.

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib`, `CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib persist::`.
- [ ] **Step 5: Verifikasi manual** — buka explorer di worktree `repo-a`: `node_modules` tidak tampil; toggle → tampil redup; ubah file dari terminal → tanda `M` muncul; ganti space → root berganti; header path terpotong di tengah, klik → tersalin.
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: explorer panel with lazy file tree, git marks and file search"`

---

### Task 5: Viewer kode — CodeMirror 6 baca-saja + seleksi baris

**Files:**
- Create: `src/components/ViewerPane.svelte` (bar tab + isi satu grup), `src/components/CodeView.svelte`, `src/lib/cm-setup.ts`, `src/lib/selection.ts`, `src/lib/selection.test.ts`
- Modify: `package.json`

**Interfaces:**
- `cm-setup.ts`: `export function readOnlyExtensions(opts: { onGutterSelect: (range: [number, number]) => void; sent: () => [number, number][] }): Extension[]` — `EditorState.readOnly.of(true)`, `EditorView.editable.of(false)` (tetap bisa diseleksi), `lineNumbers()`, `highlightActiveLine()`, `search({ top: true })` + `keymap.of(searchKeymap)` (`Ctrl+F`, "lompat ke baris" via `gotoLine`), `syntaxHighlighting(defaultHighlightStyle)` atau tema gelap sesuai palet; gutter "terkirim" (`gutter` dengan `GutterMarker` tipis untuk baris di `sent`). Bahasa: `LanguageDescription.matchFilename(languages, name)` dari `@codemirror/language-data` → `load()` malas.
- `selection.ts`:
  - `export function lineRange(anchorLine: number, headLine: number): [number, number]` (urut naik, 1-based).
  - `export function gutterSelect(prev: [number, number] | null, line: number, shift: boolean): [number, number]` — klik = 1 baris; Shift+klik memperluas dari awal `prev`.
  - `export function textSelectionToLines(fromLine: number, toLine: number, toCol: number): [number, number]` — seleksi yang berakhir di kolom 0 baris berikut tidak menghitung baris itu.
- `ViewerPane.svelte`: tab file (nama + `PathHeader` path relatif di atas isi), tombol split, tombol tutup per tab, klik kanan tab → menu (Buka di sisi lain, Salin path, Salin path relatif, Buka di editor eksternal, Tampilkan di file manager, Kirim path ke pane fokus, Tutup). Scroll tab disimpan di `ViewerTab.scroll` saat ganti tab; `file-changed` → `fsRead` ulang dan `view.dispatch({ changes })` mengganti dokumen dengan scroll dipertahankan (posisi baris atas yang sama); `removed` → banner "File dihapus dari disk".
- `Text { truncated: true }` → banner "File lebih dari 5 MB, hanya 5 MB pertama yang ditampilkan".

- [ ] **Step 1: Tambah dependensi** (lewat `heavy`): `pnpm add codemirror@6.0.2 @codemirror/state@6.5.2 @codemirror/view@6.38.6 @codemirror/language@6.11.3 @codemirror/language-data@6.5.1 @codemirror/search@6.5.11 @codemirror/commands@6.9.0` (versi diverifikasi dulu dengan `npm view`).
- [ ] **Step 2: Test gagal**

```ts
test('gutter click and shift-extend', () => {
  expect(gutterSelect(null, 42, false)).toEqual([42, 42]);
  expect(gutterSelect([42, 42], 46, true)).toEqual([42, 46]);
  expect(gutterSelect([42, 46], 40, true)).toEqual([40, 42]);
});
test('selection ending at column 0 excludes that line', () => {
  expect(textSelectionToLines(10, 13, 0)).toEqual([10, 12]);
  expect(textSelectionToLines(10, 13, 4)).toEqual([10, 13]);
});
```

- [ ] **Step 3: Gagal** → **Step 4: Implementasi** → **Step 5: Lulus** — `heavy pnpm exec vitest run src/lib/selection.test.ts`; `heavy pnpm build` (cek chunk language-data terpisah).
- [ ] **Step 6: Verifikasi manual** — file `.ts` 20k baris scroll lancar; `Ctrl+F` mencari; tulis ke file dari terminal → isi berganti tanpa lompat scroll.
- [ ] **Step 7: Commit** — `git add src package.json pnpm-lock.yaml && git commit -m "feat: read-only code viewer with line selection"`

---

### Task 6: Viewer markdown — render, mermaid, link relatif, blok → baris

**Files:**
- Create: `src/lib/markdown.ts`, `src/lib/markdown.test.ts`, `src/components/MarkdownView.svelte`
- Modify: `src/components/ViewerPane.svelte`, `package.json`

**Interfaces:**
- `markdown.ts`:
  - `export function createRenderer(): MarkdownIt` — `html: false`, `linkify: true`, `markdown-it-task-lists` (checkbox disabled), `highlight` lewat `highlight.js` (core + bahasa umum: ts, js, json, rust, bash, css, html/xml, python, yaml, markdown, diff), fence `mermaid` dirender sebagai `<div class="mermaid" data-src="…">` (escape) untuk diproses malas.
  - Aturan core `source_lines`: setiap token blok pembuka dengan `token.map` mendapat atribut `data-line-start` = `map[0]+1`, `data-line-end` = `map[1]` (paragraf, heading, list item, tabel, fence, blockquote).
  - `export function render(md: string): string`
  - `export function resolveLink(currentRel: string, href: string): { kind: 'file'; rel: string; anchor?: string } | { kind: 'external'; url: string } | { kind: 'anchor'; id: string }` — `http(s):`/`mailto:` → external; `#x` → anchor; lainnya relatif terhadap folder `currentRel`, dinormalisasi (`..` diterapkan; keluar root → tetap dikirim, backend menolak).
  - `export function blockLines(el: Element): [number, number] | null` — baca atribut terdekat.
- `MarkdownView.svelte`: toggle "Render / Sumber" (Sumber = `CodeView` dengan bahasa markdown); mermaid: `const { default: mermaid } = await import('mermaid')`, `mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: 'dark' })`, `mermaid.run({ nodes })` setelah render; gambar relatif di markdown → `fsRead` → data URL; klik link `file` → `openFile` (di grup yang sama), `external` → opener `openUrl`; hover blok → tombol kecil "Mention" (ikon `AtIcon`/`MentionIcon`, verifikasi nama) di margin kiri yang memicu alur Task 9 dengan rentang `blockLines`. Reload `file-changed` mempertahankan scroll dengan menjangkar ke blok `data-line-start` teratas yang terlihat.

- [ ] **Step 1: Tambah dependensi** (lewat `heavy`, versi diverifikasi): `pnpm add markdown-it@14.1.0 markdown-it-task-lists@2.1.1 highlight.js@11.11.1 mermaid@11.12.0 && pnpm add -D @types/markdown-it@14.1.2`.
- [ ] **Step 2: Test gagal**

```ts
test('blocks carry source lines', () => {
  const html = render('# T\n\npara one\nstill one\n\n- a\n- b\n\n```ts\nx\n```\n');
  expect(html).toContain('<h1 data-line-start="1" data-line-end="1">');
  expect(html).toContain('<p data-line-start="3" data-line-end="4">');
  expect(html).toMatch(/<pre[^>]*data-line-start="9" data-line-end="11"/);
});
test('raw html is not rendered', () => { expect(render('<script>x</script>')).not.toContain('<script>'); });
test('mermaid fence becomes a lazy node', () => { expect(render('```mermaid\ngraph TD;A-->B\n```')).toContain('class="mermaid"'); });
test('relative links resolve against current file', () => {
  expect(resolveLink('docs/a/x.md', '../b.md#h')).toEqual({ kind: 'file', rel: 'docs/b.md', anchor: 'h' });
  expect(resolveLink('x.md', 'https://e.com')).toEqual({ kind: 'external', url: 'https://e.com' });
});
test('task list checkboxes', () => { expect(render('- [x] done')).toContain('type="checkbox"'); });
```

- [ ] **Step 3: Gagal** → **Step 4: Implementasi** → **Step 5: Lulus** — `heavy pnpm exec vitest run src/lib/markdown.test.ts`; `heavy pnpm build` (mermaid di chunk terpisah).
- [ ] **Step 6: Commit** — `git add src package.json pnpm-lock.yaml && git commit -m "feat: markdown viewer with mermaid, task lists and source-line blocks"`

---

### Task 7: Gambar, biner, split view 2 grup

**Files:**
- Create: `src/components/ImageView.svelte`, `src/components/BinaryInfo.svelte`, `src/components/ViewerArea.svelte`
- Modify: `src/components/ViewerPane.svelte`, `src/components/ExplorerPanel.svelte`, `src-tauri/src/app/persist.rs`

**Interfaces:**
- `Persisted` + `viewer_split: String` (`"row"` default | `"column"`), `viewer_ratio: f32` (default 0.5).
- `ImageView`: `<img src={dataUrl}>` fit ke area, tombol 100% / fit; svg juga lewat data URL `image/svg+xml` di `<img>` (tidak di-inline, script svg tidak jalan).
- `BinaryInfo`: ukuran (format `1,2 MB`), tombol "Buka dengan aplikasi lain" → `fs_open_external` (Task 10).
- `ViewerArea`: 1 atau 2 `ViewerPane`; pemisah bisa di-drag (`setRatio`); `Ctrl+\` (fokus di viewer) → `toggleSplit`; menu "Pisah atas/bawah" ↔ "Pisah kiri/kanan"; drag tab ke tepi kanan/bawah viewer → `openOtherSide` (drop zone 48 px, garis sisip tampil; `Esc` batal); grup yang terakhir diklik/difokus = `lastGroup` (pohon membuka file di sana).

- [ ] **Step 1: Test gagal** — tambah ke `viewer-state.test.ts`:

```ts
test('last active group receives files from the tree', () => {
  let s = openOtherSide(openFile(EMPTY, '/r', 'a.md'), 0, 0);
  s = focusGroup(s, 0); s = openFile(s, '/r', 'b.ts');
  expect(s.groups[0].tabs.map(t => t.rel)).toEqual(['a.md', 'b.ts']);
});
test('same file in two groups keeps separate scroll', () => {
  let s = openOtherSide(openFile(EMPTY, '/r', 'a.md'), 0, 0);
  s = setScroll(s, 0, 0, 120); expect(s.groups[1].tabs[0].scroll).toBe(0);
});
```
dengan `focusGroup(s, g)` dan `setScroll(s, g, i, px)`.

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/viewer-state.test.ts`.
- [ ] **Step 5: Verifikasi manual** — `README.md` Render di kiri, Sumber di kanan; `Ctrl+\` membuka/menutup split; rasio diingat setelah restart; png dan svg tampil, `.zip` → info + tombol.
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: image preview, binary info and two-group split viewer"`

---

### Task 8: Pelacakan pane terakhir aktif + kirim ke pane

**Files:**
- Create: `src/lib/last-pane.ts`, `src/lib/last-pane.test.ts`, `src/lib/mention.ts`, `src/lib/mention.test.ts`
- Modify: `src/components/TerminalHost.svelte`, `src/lib/stores.ts`, `src-tauri/src/app/persist.rs`

**Interfaces:**
- `last-pane.ts`:
  - `export type PaneRef = { session: string; paneId: string }`
  - `export const lastActivePane: Writable<PaneRef | null>` — diisi saat: user mengetik di TerminalHost (`onData` → `focusedPaneId` view session itu), klik kiri di pane (hit-test Plan 2a → pane itu), klik item agent/favorit/palette yang memfokus pane, event `pane_focused` **hanya** bila window GUI fokus dan input user terjadi < 1 s sebelumnya (fokus dari TUI lain tidak mengubahnya).
  - `export function paneLabel(ref: PaneRef, views: Record<string, SessionView>): { name: string; status: AgentStatus; where: string } | null` — `name` = label pane / agent / `pane <n>`, `where` = `session › space › tab`.
  - `export function paneChoices(views: Record<string, SessionView>, openTabs: string[]): PaneRef[]` — untuk dropdown/`Tab` di popover (pane agent dulu).
- `mention.ts`:
  - `export type RefFormat = 'path' | 'at'`
  - `export function formatRef(rel: string, range: [number, number] | null, fmt: RefFormat): string` — `src/lib/grouping.ts:42-46`, satu baris `:42`, tanpa rentang = path saja; `at` → `@src/lib/grouping.ts#L42-46` (tanpa rentang `@src/lib/grouping.ts`).
  - `export function fence(lang: string, lines: string): string` — blok kode berpagar; pagar diperpanjang bila isi mengandung ``` .
  - `export type Outgoing = { text: string; bracketed: boolean; submit: boolean }`
  - `export function buildMention(o: { ref: string; detail: string; include: { lang: string; text: string } | null; mode: 'send' | 'insert' }): Outgoing` — teks tanpa `include` = `ref` + (" " + detail bila ada); dengan `include` = `ref` + "\n" + fence + ("\n" + detail bila ada); `bracketed` = teks mengandung "\n"; `submit` = `mode === 'send' && detail.trim() !== ''` (detail kosong + Enter = hanya referensi, tanpa submit).
  - `export function sendPlan(out: Outgoing): { method: string; params: (paneId: string) => object }[]` — bracketed → `pane.send_text { text: "\x1b[200~" + text + "\x1b[201~" }`, selain itu `pane.send_text { text }`; lalu bila `submit` → `pane.send_input { keys: [ENTER_KEY] }`. `ENTER_KEY` = nama key Enter herdr (cek `herdr api schema --json` → `pane.send_input.keys`; dicatat di test sebagai konstanta).
- `Persisted` + `mention_include_lines: bool` (default `false`), `mention_format: String` (`"path"` default | `"at"`).

- [ ] **Step 1: Test gagal**

```ts
test('reference formats', () => {
  expect(formatRef('src/lib/grouping.ts', [42, 46], 'path')).toBe('src/lib/grouping.ts:42-46');
  expect(formatRef('src/a.ts', [7, 7], 'path')).toBe('src/a.ts:7');
  expect(formatRef('docs', null, 'path')).toBe('docs');
  expect(formatRef('src/a.ts', [1, 3], 'at')).toBe('@src/a.ts#L1-3');
});
test('enter submits only with detail; include lines is bracketed', () => {
  expect(buildMention({ ref: 'a.ts:1', detail: '', include: null, mode: 'send' })).toEqual({ text: 'a.ts:1', bracketed: false, submit: false });
  const o = buildMention({ ref: 'a.ts:1-2', detail: 'kenapa ini?', include: { lang: 'ts', text: 'x\ny' }, mode: 'send' });
  expect(o.bracketed).toBe(true); expect(o.submit).toBe(true);
  expect(o.text).toBe('a.ts:1-2\n```ts\nx\ny\n```\nkenapa ini?');
  expect(buildMention({ ref: 'a.ts:3', detail: 'cek', include: null, mode: 'send' }).text).toBe('a.ts:3 cek');
  expect(buildMention({ ref: 'a', detail: 'x', include: null, mode: 'insert' }).submit).toBe(false);
});
test('send plan wraps bracketed paste then enter', () => {
  const p = sendPlan({ text: 'a\nb', bracketed: true, submit: true });
  expect(p.map(s => s.method)).toEqual(['pane.send_text', 'pane.send_input']);
  expect(p[0].params('p1')).toEqual({ pane_id: 'p1', text: '\x1b[200~a\nb\x1b[201~' });
});
test('fence grows past inner backticks', () => { expect(fence('md', 'x\n```\ny')).toMatch(/^````md\n/); });
test('last pane ignores focus from other clients', () => { /* pane_focused tanpa input GUI < 1 s → lastActivePane tetap */ });
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/mention.test.ts src/lib/last-pane.test.ts`.
- [ ] **Step 5: Live check** — di session uji: `python3 spikes/probe.py call hs-p2b pane.send_text '{"pane_id":"<p>","text":"\u001b[200~echo a\necho b\u001b[201~"}'` di pane zsh → dua baris muncul tanpa tereksekusi; lalu `pane.send_input` dengan `ENTER_KEY` → tereksekusi. Catat hasil di `docs/spikes/2026-11-27-p2-spikes.md` bagian "Mention".
- [ ] **Step 6: Commit** — `git add src src-tauri docs/spikes && git commit -m "feat: last active pane tracking and mention payload rules"`

---

### Task 9: Popover mention `Alt+K`

**Files:**
- Create: `src/components/MentionPopover.svelte`
- Modify: `src/components/CodeView.svelte`, `src/components/MarkdownView.svelte`, `src/components/FileTree.svelte`, `src/components/ViewerPane.svelte`

**Interfaces:**
- Consumes: Task 8 (`buildMention`, `sendPlan`, `lastActivePane`, `paneLabel`, `paneChoices`), `herdrCall`, `toast`.
- Perilaku:
  - `Alt+K` saat fokus di viewer (grup mana pun): seleksi/rentang gutter/blok markdown → referensi dengan baris; tanpa seleksi → seluruh file (path relatif saja). Fokus di pohon → item yang disorot (file/folder).
  - Popover di dekat seleksi (dijepit ke viewport): baris referensi (monospace, wrap), textarea "Detail…" langsung fokus, header tujuan = nama pane + titik status + `session › space` (dropdown; `Tab` = pilihan berikutnya dari `paneChoices`), checkbox "Sertakan isi baris" (diingat di prefs). Tanpa pane tujuan → teks "Belum ada pane aktif. Klik atau ketik di pane dulu." dan tombol kirim nonaktif.
  - `Enter` = kirim + submit; `Shift+Enter` = baris baru; `Alt+Enter` = sisipkan tanpa submit lalu fokus pindah ke tab session + pane itu (`activate`, `workspace.focus`, `pane.focus`, fokus xterm); `Esc` = batal.
  - Setelah kirim: toast "Terkirim ke <pane>" dengan tombol "Buka pane"; fokus tetap di viewer; rentang ditambahkan ke `ViewerTab.sent` (gutter tipis, hanya selama tab terbuka).
  - Error API → popover tetap terbuka + pesan error di dalamnya.

- [ ] **Step 1: Test gagal** — `src/lib/mention.test.ts`:

```ts
test('popover key map', () => {
  expect(popoverKey({ key: 'Enter', shiftKey: false, altKey: false })).toBe('send');
  expect(popoverKey({ key: 'Enter', shiftKey: true, altKey: false })).toBe(null);
  expect(popoverKey({ key: 'Enter', shiftKey: false, altKey: true })).toBe('insert');
  expect(popoverKey({ key: 'Escape', shiftKey: false, altKey: false })).toBe('cancel');
  expect(popoverKey({ key: 'Tab', shiftKey: false, altKey: false })).toBe('nextTarget');
});
test('alt+k only from viewer or tree', () => {
  expect(isMentionKey({ code: 'KeyK', altKey: true, ctrlKey: false, metaKey: false, shiftKey: false }, 'viewer')).toBe(true);
  expect(isMentionKey({ code: 'KeyK', altKey: true, ctrlKey: false, metaKey: false, shiftKey: false }, 'terminal')).toBe(false);
});
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/mention.test.ts`.
- [ ] **Step 5: Verifikasi manual** — buka `src/lib/grouping.ts`, pilih baris 42–46 di gutter, `Alt+K`, ketik "jelaskan", `Enter` → pane Claude Code menerima `src/lib/grouping.ts:42-46 jelaskan` dan langsung memproses; ulangi dengan "Sertakan isi baris" → isi tidak tereksekusi per baris; `Alt+Enter` → teks tersisip, fokus di pane; tujuan pane di session lain bekerja.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: Alt+K mention popover to the last active pane"`

---

### Task 10: Path di terminal (Ctrl+klik) + aksi file

**Files:**
- Create: `src/lib/term-links.ts`, `src/lib/term-links.test.ts`, `src-tauri/src/fs/external.rs`
- Modify: `src/components/TerminalHost.svelte`, `src/components/FileTree.svelte`, `src/components/ViewerPane.svelte`, `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs`

**Interfaces:**
- `term-links.ts`:
  - `export type PathHit = { start: number; end: number; path: string; line?: number; col?: number }` (kolom 0-based dalam teks pane)
  - `export function findPaths(text: string): PathHit[]` — pola `[./~]?[\w@.+-]+(/[\w@.+-]+)+(\.\w+)?` dan nama file dengan ekstensi (`README.md`), sufiks `:42`, `:42:7`, `(42,7)`; abaikan URL (`https?://`).
  - `export function paneSlice(lineText: string, rect: Rect, crop: Crop): { text: string; offset: number }` — potong teks baris buffer xterm ke kolom pane (`rect.x .. rect.x+width`), karena satu baris layar memuat beberapa pane berdampingan.
- Link provider: `term.registerLinkProvider({ provideLinks(y, cb) })` — baris buffer `y` → pane lewat `paneAt` (Plan 2a) pada kolom kursor → `paneSlice` → `findPaths` → link aktif hanya dengan `Ctrl` (macOS `Cmd`) ditekan (`activate(e)` cek `e.ctrlKey || e.metaKey`); resolve path relatif terhadap `pane.cwd` (di frontend hanya digabung jadi `rel` relatif terhadap `spaceRoot` bila berada di bawahnya; di luar root → toast "File di luar folder space"). Buka explorer bila tertutup → `openFile` → lompat ke baris.
- `external.rs`:
  - `pub fn editor_command(visual: Option<&str>, editor: Option<&str>) -> Option<Vec<String>>` — `$VISUAL` lalu `$EDITOR`, dipecah `shell_words::split`; editor terminal (`vi`, `vim`, `nvim`, `nano`, `emacs -nw`, `hx`, `micro`) → `None` (tidak bisa dibuka tanpa terminal; pakai aplikasi default OS).
  - Command `fs_open_external(root, rel)` — `resolve` lalu editor GUI dari env (Linux/macOS diambil dari login shell env sekali saat start) atau opener `open_path` (aplikasi default OS).
  - "Tampilkan di file manager" → opener `reveal_item_in_dir`; "Kirim path ke pane fokus" → `pane.send_text { text: <rel> }` ke `lastActivePane` (tanpa submit).

- [ ] **Step 1: Test gagal**

```ts
test('finds paths with line and col, skips urls', () => {
  expect(findPaths('error at src/a.ts:42:7 see docs/x.md')).toEqual([
    { start: 9, end: 22, path: 'src/a.ts', line: 42, col: 7 },
    { start: 27, end: 36, path: 'docs/x.md' }]);
  expect(findPaths('open https://x.dev/a/b.md now')).toEqual([]);
});
test('pane slice keeps only the pane columns', () => {
  const line = 'LEFT PANE TEXT src/a.ts | right/b.ts:3';
  expect(paneSlice(line, { x: 0, y: 0, width: 23, height: 1 }, NO_CROP)).toEqual({ text: 'LEFT PANE TEXT src/a.ts', offset: 0 });
  expect(paneSlice(line, { x: 26, y: 0, width: 12, height: 1 }, NO_CROP).text).toBe('right/b.ts:3');
});
```
```rust
#[test] fn editor_choice() {
    assert_eq!(editor_command(Some("code --wait"), None), Some(vec!["code".into(), "--wait".into()]));
    assert_eq!(editor_command(Some("nvim"), Some("code")), None);
    assert_eq!(editor_command(None, None), None);
}
```

- [ ] **Step 2: Gagal** → **Step 3: Implementasi** → **Step 4: Lulus** — `heavy pnpm exec vitest run src/lib/term-links.test.ts`; `CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib fs::external`.
- [ ] **Step 5: Verifikasi manual** — `rg -n foo` di pane kiri saat pane kanan berisi path lain: Ctrl+klik `src/x.ts:12` membuka file pada baris 12; klik tanpa Ctrl tetap diteruskan ke TUI (mouse herdr tidak terganggu).
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: ctrl+click terminal paths and file actions"`

---

### Task 11: Verifikasi akhir Plan 2b

**Files:**
- Modify: `docs/manual-checklist.md`

- [ ] **Step 1: Seluruh test + build (berurutan)**

```bash
<ws>/run/heavy pnpm exec vitest run
CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib
CARGO_BUILD_JOBS=2 <ws>/run/heavy pnpm tauri build --debug --no-bundle
```
Expected: PASS, build OK; `dist/assets` memisahkan chunk mermaid dan bahasa CodeMirror (bundle awal tidak memuatnya).

- [ ] **Step 2: Checklist manual** — Review Focus 1–5 + cermin layout (Plan 2a) dengan explorer terbuka: urutan `pohon · viewer · terminal · sidebar`. Catat di `docs/manual-checklist.md` per OS.
- [ ] **Step 3: Commit** — `git add docs/manual-checklist.md && git commit -m "docs: plan 2b manual checklist"`
