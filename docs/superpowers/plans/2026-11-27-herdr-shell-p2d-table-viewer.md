# Herdr Shell — Plan 2d: Table viewer, agent references, notification center, minimized terminal

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open `.csv .tsv .xlsx .xlsm .xls .ods` in the viewer as a read-only, two-axis virtual grid (sheet tabs, header toggle, resizable columns, selection, Ctrl+C as TSV, Ctrl+F, view-only sort, Alt+K range mention with preview, live reload), let the user copy pane/space/tab IDs plus a ready-to-paste "reference for an agent" with `herdr` CLI commands, keep an in-app notification history behind a bell button, and minimize the terminal while reading files without resizing the herdr PTY.

**Architecture:** Rust owns every byte of table data. A `fs::table` module opens a file behind the same root checks as `fs_read`, keeps a parsed source in a bounded cache (CSV: row-offset index, LRU 4; spreadsheet: one parsed sheet, LRU 1), and answers windowed page requests (row offset/limit + column offset/limit). Sort and search run in Rust and return row indices or hits, never the sheet. The frontend is a lazily loaded `TableView.svelte` whose windowing, page cache (≤ 20 pages), selection and reference text are pure functions in `src/lib/table-grid.ts`. Part B is a pure text builder `src/lib/agent-ref.ts` wired into the existing menus, palette and mention popover. The notification center is a Rust `inbox` module fed by the existing desktop notifiers at the point where they fire (so suppression and dedup are inherited), persisted with `datafile`, pushed to the frontend as an event. Minimizing the terminal is a CSS state of `<main>` plus a resize guard in `TerminalHost`; the xterm instance is never remounted.

**Tech Stack:** Plans 1–2c, plus Rust `csv = "=1.4.0"` and `calamine = { version = "=0.38.0", default-features = false, features = ["dates"] }` (rust-version 1.88; pulls `quick-xml 0.42` already in `Cargo.lock`, adds `zip 9`); dev-dependency `rust_xlsxwriter = "=0.104.0"` (test fixtures and perf data only). Latin-1 is decoded by hand (byte → `char`), no `encoding_rs` dependency. Versions were checked with `cargo search`/`cargo info` on 2026-11-27; if `cargo update -p` shows a newer patch at execution time keep the pinned one. No frontend packages are added.

**Spec:** `docs/superpowers/specs/2026-11-26-herdr-shell-design.md` (point 24 incl. the performance bullet, points 26–33; point 21 for mention and viewer behaviour, points 17/23 for strips and mirroring)

**Prerequisites:** Plan 2b (viewer, `fs_read`, `onFileChanged`, `MentionPopover`, `mentionDraft`) and 2a (`openMenu`, palette `extra`, `toast`).

## Global Constraints

- **Cross-OS: Linux, macOS, Windows.** Paths reach the backend only as `root` + `rel`; every table command does `root_of` (= `paths::allowed_root`) then `fs::safe::resolve`, exactly like `fs_read`. Out-of-root → `"path di luar folder space"`.
- **Read-only.** No table command writes, renames or locks the file. Sort is a view; the file never changes.
- **Size cap:** file > 50 MB (`MAX_TABLE_BYTES = 50 * 1024 * 1024`) → error `"File lebih dari 50 MB, tidak dibuka sebagai tabel"`; the tab then offers "Lihat mentah" (CSV/TSV only).
- **CSV row cap:** at most `MAX_CSV_ROWS = 10_000_000` records are indexed; beyond → `truncated: true` and the notice `"Hanya 10.000.000 baris pertama yang ditampilkan"`.
- **Two-axis virtualization (user requirement):** only visible rows and visible columns plus overscan (8 rows, 3 columns) are in the DOM; fixed row height `ROW_H = 24` px; `MIN_COL_W = 60` px so a 1920×1080 viewport stays under 3 000 grid cells. Never load a whole sheet into the webview.
- **Windowed backend:** page = up to `PAGE_ROWS = 200` rows × `PAGE_COLS = 50` columns; frontend keeps at most `MAX_PAGES = 20` pages (LRU) per open table; backend rejects `row_limit > 500` or `col_limit > 200`.
- **Sort and search run in Rust** over the whole sheet and return a permutation (kept in Rust) / hit list (capped at 10 000). Sort is numeric-aware (both cells parse as `f64` → numeric compare, else case-insensitive string compare), stable, empty cells last in both directions; the header row (when on) never moves.
- **Excel in memory:** `calamine` parses one sheet; the parsed sheet stays in Rust (LRU of exactly one sheet), formulas range loaded lazily on first formula request.
- **No polling.** Reload only on `file-changed` for the open `(root, rel)`; backend cache key = canonical path + mtime + length, so a changed file is re-parsed on the next request.
- **Lazy chunk:** `TableView.svelte` and `table-grid.ts` load through `lazyComponent` only when a table tab is shown; `dist/assets` must show them in their own chunk.
- **Row numbers:** "baris" in references and the row-number gutter = 1-based record number of the file (header record = 1), even when sorted; CSV records with quoted newlines count once.
- **Cell display:** dates ISO (`2026-11-27`, or `2026-11-27 09:30:00` when the time is not midnight); numbers as calamine/CSV text, right-aligned; booleans `TRUE`/`FALSE`; errors as their Excel code (`#DIV/0!`).
- Shortcuts only while focus is in the grid: `Ctrl/Cmd+C`, `Ctrl/Cmd+F`, `Ctrl/Cmd+A`, arrows (+Shift), PageUp/PageDown, Home/End, `Esc`; `Alt+K` stays in `ViewerPane`. Nothing is intercepted in the terminal.
- **Agent reference:** text built only from `SessionView` + `SessionInfo.socket`; labels pass through `sanitize` from `mention.ts` and are collapsed to one line; IDs are copied verbatim; the socket path goes through `shellQuote(path, isWindows())`.
- **Notification center:** entries are recorded only where a desktop notification is actually sent (after `notify::suppress`), plus queue "task selesai" (inbox only, no desktop popup). File `notifications.json` in app data: `{ "version": 1, "entries": [...] }`, newest last, cap `INBOX_CAP = 200`, written with `datafile::update_json`; wrong version or corrupt → empty (corrupt file set aside by `datafile`). No polling: the frontend loads once, then follows the `inbox-changed` event.
- **Minimized terminal:** `TerminalHost` stays mounted; while minimized it sends **no** `pty_resize` and calls no `term.resize`/fit; on restore it fits once. Persisted as `Persisted.terminal_minimized` (`#[serde(default)]`), effective only while a viewer tab is open. Shortcut `Ctrl+Shift+M` / `Cmd+Shift+M` (`KeyM`, free in `shortcuts.ts`).
- Hugeicons only (`ArrowUp01Icon`, `ArrowDown01Icon`, `Copy01Icon`, …), 16 px. Indonesian copy exactly as written in tasks; sidebar text never truncated.
- **Machine memory safety (mandatory):** every `cargo` / `pnpm` goes through `<ws>/run/heavy` with `CARGO_BUILD_JOBS=2`; check `memstatus` first; **never change `[profile.*]` in `Cargo.toml`**; at most 2 parallel agents in separate worktrees. The release-mode perf test runs once, in Task 11 only.
- Scoped tests per task; full build only in Task 11.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; no push unless asked.

## Review Focus

1. A CSV that is UTF-8 for 40 MB and has one Latin-1 byte near the end → whole file decoded as Latin-1 (no `�` in other rows, no panic); a BOM file shows no stray `\u{feff}` in A1. (Task 1)
2. File rewritten by an agent while open (rows appended, then shortened to fewer rows) → grid reloads, scroll kept, selection clamped, no out-of-range page request errors shown. (Tasks 3, 5)
3. Sorted view + Alt+K on a multi-row selection → reference names the **original** rows (`baris 3, 7–9`), never display positions; > 20 runs → refused with a toast, nothing sent. (Tasks 4, 6)
4. 1 000 000-row CSV and 200-column xlsx: scrolling fast to the bottom/right keeps DOM cells < 3 000 and never requests more than the visible pages (stale responses for pages scrolled past are dropped, not rendered). (Tasks 4, 5, 8)
5. Agent reference for a pane whose label contains a newline or ESC sequence → one clean line; socket path with a space is quoted; the read-only variant contains no `send`, `prompt` or `run` command. (Task 7)

Also checked by tests in their tasks, lower priority: herdr reconnect replaying a snapshot where an agent is already `done` adds no inbox entry (Task 8); minimizing while a resize timer is pending still sends nothing (Task 10).

---

### Task 1: CSV source — sniffing, encoding, row index, windowed reads

**Files:**
- Create: `src-tauri/src/fs/table/mod.rs`, `src-tauri/src/fs/table/source.rs`, `src-tauri/src/fs/table/csv_src.rs`
- Modify: `src-tauri/src/fs/mod.rs` (`pub mod table;`), `src-tauri/Cargo.toml` (`csv = "=1.4.0"`)

**Interfaces:**
- `source.rs`:
  - `pub struct Cell { pub text: String, pub kind: char }` — kind `'s'` string, `'n'` number, `'d'` date, `'b'` bool, `'e'` error, `' '` empty.
  - `pub trait Source: Send { fn rows(&self) -> usize; fn cols(&self) -> usize; fn read(&mut self, rows: &[u32], cols: std::ops::Range<usize>) -> Result<Vec<Vec<Cell>>, String>; fn scan(&mut self, cols: std::ops::Range<usize>, f: &mut dyn FnMut(u32, &[Cell]) -> bool) -> Result<(), String>; fn formula(&mut self, row: u32, col: usize) -> Result<Option<String>, String>; }` — `read` returns one `Vec<Cell>` per requested row, padded with empty cells to `cols.len()`; `scan` visits records in file order and stops when `f` returns `false`.
- `csv_src.rs`:
  - `pub fn sniff_delimiter(head: &[u8]) -> u8` — candidates `,` `;` `\t` `|`; over the first ≤ 20 complete lines of `head` (quote-aware: `"` toggles), pick the candidate whose most common per-line count is > 0 and appears on the most lines; ties by that candidate order; none → `,`.
  - `pub struct CsvIndex { pub offsets: Vec<u32>, pub cols: usize, pub delimiter: u8, pub latin1: bool, pub bom: bool, pub truncated: bool }` — `offsets[i]` = byte offset of record `i` (u32 is enough under the 50 MB cap).
  - `pub fn build_index(path: &Path, delimiter: Option<u8>) -> Result<CsvIndex, String>` — `None` = sniff from the first 64 KiB; `.tsv` callers pass `Some(b'\t')`. One pass with `csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(d)` over `ByteRecord`s, recording `position().byte()`; `latin1 = true` as soon as any record is not valid UTF-8; `cols` = max field count; BOM (`EF BB BF`) skipped and flagged.
  - `pub struct CsvSource { path: PathBuf, index: CsvIndex }` + `impl Source` — `read` seeks to `offsets[r]` per row (consecutive rows read sequentially without re-seeking); decode UTF-8 or Latin-1 (`bytes.iter().map(|&b| b as char)`); kind `'n'` when the trimmed text parses as `f64`, `' '` when empty, else `'s'`; `formula` → `Ok(None)`.
- `mod.rs`: `pub const MAX_TABLE_BYTES: u64 = 50 * 1024 * 1024; pub const MAX_CSV_ROWS: usize = 10_000_000; pub const TOO_LARGE: &str = "File lebih dari 50 MB, tidak dibuka sebagai tabel";`

- [ ] **Step 1: Failing tests** (in `csv_src.rs`)

```rust
#[test] fn sniffs_delimiters() {
    assert_eq!(sniff_delimiter(b"a,b,c\n1,2,3\n"), b',');
    assert_eq!(sniff_delimiter(b"a;b;c\n1;2,5;3\n"), b';');
    assert_eq!(sniff_delimiter(b"a\tb\n1\t2\n"), b'\t');
    assert_eq!(sniff_delimiter(b"a|b\n1|2\n"), b'|');
    assert_eq!(sniff_delimiter(b"\"x;y\",b\n\"1;2\",3\n"), b',');
    assert_eq!(sniff_delimiter(b"single\n"), b',');
}
#[test] fn bom_and_quoted_newlines() {
    // "\u{feff}name,note\nA,\"two\nlines\"\nB,x\n" → 3 records, cols 2, bom true, A1 == "name"
}
#[test] fn latin1_fallback_whole_file() {
    // "naïve" as UTF-8 in row 1, byte 0xE9 in row 3 → latin1 true; row 3 cell == "café" ("caf" + 0xE9)
}
#[test] fn windowed_read_pads_and_slices() {
    // 5 records, ragged "a,b,c" / "d" / ... ; read(&[1,3], 1..3) → 2 rows × 2 cells, missing → kind ' '
}
#[test] fn number_kind() { /* "12", " -3.5 ", "1e3" → 'n'; "12a" → 's'; "" → ' ' */ }
```

- [ ] **Step 2: Run, expect FAIL** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib fs::table::csv_src`
- [ ] **Step 3: Implement** `source.rs`, `csv_src.rs`, constants in `mod.rs`; add `csv` to `Cargo.toml`.
- [ ] **Step 4: Run, expect PASS** (same command).
- [ ] **Step 5: Commit** — `git add src-tauri && git commit -m "feat: indexed CSV source for the table viewer"`

---

### Task 2: Spreadsheet source — calamine, ISO dates, lazy formulas

**Files:**
- Create: `src-tauri/src/fs/table/sheet_src.rs`, `scripts/gen-table-fixtures.py`, `src-tauri/tests/fixtures/table/sample.xls`, `src-tauri/tests/fixtures/table/sample.ods`
- Modify: `src-tauri/src/fs/table/mod.rs`, `src-tauri/Cargo.toml` (`calamine`, dev `rust_xlsxwriter`)

**Interfaces:**
- `pub fn sheet_names(path: &Path) -> Result<Vec<String>, String>` (`open_workbook_auto`).
- `pub struct SheetSource { path: PathBuf, sheet: String, data: calamine::Range<calamine::Data>, formulas: Option<calamine::Range<String>> }` + `impl Source`.
- `pub fn load_sheet(path: &Path, index: usize) -> Result<SheetSource, String>` — out-of-range index → `"Sheet tidak ditemukan"`; rows/cols from `data.end()` (absolute positions: a range starting at B3 still reports row 0 / col 0 as empty so A1 addressing stays true).
- `pub fn cell_of(d: &calamine::Data) -> Cell` — `DateTime` → ISO via `as_datetime()` (`%Y-%m-%d` when time is 00:00:00, else `%Y-%m-%d %H:%M:%S`), kind `'d'`; `DateTimeIso`/`DurationIso` → text as-is, `'d'`; `Float`/`Int` → `to_string()` (`1.0` shows `1`), `'n'`; `Bool` → `TRUE`/`FALSE`, `'b'`; `Error(e)` → Excel code (`#DIV/0!`, `#N/A`, …), `'e'`; `Empty` → `' '`.
- `formula(row, col)` loads `worksheet_formula(sheet)` on first call (re-opening the workbook), caches it, returns `Some("=…")` for non-empty formula text (prefix `=` when calamine omits it).
- Fixtures: `scripts/gen-table-fixtures.py` writes `sample.xls` (needs `xlwt==1.3.0`, run in a throwaway venv in the scratch dir, never installed globally) and `sample.ods` (stdlib `zipfile`: `mimetype` stored first, `content.xml` with two sheets `Data` and `Kosong`, one `office:date-value="2026-11-27"` cell). Content: header `nama,jumlah,tanggal` + 3 rows with generic names (`Alpha`, `Beta`, `Gamma`). Commit the binaries (< 20 KB each) and the script. `.xlsx` fixtures are generated inside tests with `rust_xlsxwriter` (formula with cached result via `Formula::new("=SUM(B2:B3)").set_result("5")`, date cell with a date format, a sheet named `Data 2026`).

- [ ] **Step 1: Generate fixtures** — `python3 -m venv <scratch>/fx && <scratch>/fx/bin/pip install xlwt==1.3.0 && <scratch>/fx/bin/python scripts/gen-table-fixtures.py src-tauri/tests/fixtures/table`; check both files exist.
- [ ] **Step 2: Failing tests** (in `sheet_src.rs`)

```rust
#[test] fn xlsx_values_dates_formulas() {
    // write tmp xlsx with rust_xlsxwriter: A1 "nama", B2 2, B3 3, B4 =SUM(B2:B3) cached 5, C2 date 2026-11-27, C3 datetime 2026-11-27 09:30
    let mut s = load_sheet(&p, 0).unwrap();
    let r = s.read(&[1, 2, 3], 0..3).unwrap();
    assert_eq!(r[0][2].text, "2026-11-27"); assert_eq!(r[0][2].kind, 'd');
    assert_eq!(r[1][2].text, "2026-11-27 09:30:00");
    assert_eq!(r[2][1].text, "5"); assert_eq!(r[2][1].kind, 'n');
    assert_eq!(s.formula(3, 1).unwrap().as_deref(), Some("=SUM(B2:B3)"));
    assert_eq!(s.formula(1, 1).unwrap(), None);
}
#[test] fn sheet_names_and_bad_index() { /* names == ["Sheet1", "Data 2026"]; load_sheet(&p, 9) → Err("Sheet tidak ditemukan") */ }
#[test] fn offset_range_keeps_a1() { /* only C3 filled → rows()==3, cols()==3, read(&[2], 0..3)[0][2].text == "x" */ }
#[test] fn xls_and_ods_fixtures() {
    // fixtures dir via env!("CARGO_MANIFEST_DIR"): both open, A1 == "nama", ods date cell == "2026-11-27", ods sheet_names == ["Data", "Kosong"]
}
#[test] fn error_and_bool_cells() { /* Data::Error(CellErrorType::Div0) → "#DIV/0!", 'e'; Data::Bool(true) → "TRUE", 'b' */ }
```

- [ ] **Step 3: Run, expect FAIL** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib fs::table::sheet_src`
- [ ] **Step 4: Implement**; add `calamine = { version = "=0.38.0", default-features = false, features = ["dates"] }` and `[dev-dependencies] rust_xlsxwriter = "=0.104.0"`. Run `cargo tree -d -e normal --manifest-path src-tauri/Cargo.toml | grep -E "quick-xml|zip|chrono"` and note new duplicate versions in the commit body.
- [ ] **Step 5: Run, expect PASS.**
- [ ] **Step 6: Commit** — `git add src-tauri scripts && git commit -m "feat: spreadsheet source with ISO dates and lazy formulas"`

---

### Task 3: Table service — cache, views, sort, search, copy, Tauri commands

**Files:**
- Create: `src-tauri/src/fs/table/ops.rs`, `src-tauri/src/fs/table/cache.rs`
- Modify: `src-tauri/src/fs/table/mod.rs`, `src-tauri/src/app/commands.rs`, `src-tauri/src/lib.rs` (manage `TableCache`, register commands), `src/lib/api.ts`, `src/lib/types.ts`

**Interfaces:**
- Types (serde camelCase; mirrored in `types.ts`):
  - `TableMeta { kind: "csv" | "sheet", sheets: Vec<String>, sheet: usize, rows: usize, cols: usize, delimiter: Option<String>, encoding: Option<String> /* "utf-8" | "latin-1" */, truncated: bool }` (`sheets` empty for CSV).
  - `ViewReq { sheet: usize, header: bool, sort: Option<SortReq> }`, `SortReq { col: usize, desc: bool }`.
  - `Page { rows: Vec<u32> /* original record index per display row */, cells: Vec<Vec<String>>, kinds: Vec<String> /* one char per cell */, header: Option<Vec<String>> /* record 0 for the column window when view.header */ }`.
  - `CellDetail { value: String, formula: Option<String> }`; `SearchHits { hits: Vec<(u32, u32)> /* (display row, col) */, total: usize, capped: bool }`.
- Display rows: with `header`, display row `i` = record `i + 1`, count `rows - 1`; with `sort`, display row `i` = `perm[i]`.
- `ops.rs`:
  - `pub fn compare_cells(a: &str, b: &str) -> std::cmp::Ordering` (numeric-aware, case-insensitive; empty handled by caller).
  - `pub fn sort_perm(src: &mut dyn Source, col: usize, desc: bool, header: bool) -> Result<Vec<u32>, String>` — one `scan` collecting the column, stable sort, empties last in both directions, header record excluded.
  - `pub fn search(src: &mut dyn Source, order: &dyn Fn(u32) -> Option<u32> /* record → display row */, query: &str, cap: usize) -> Result<SearchHits, String>` — case-insensitive substring over all columns; hits sorted by (display row, col).
  - `pub fn to_tsv(rows: &[Vec<String>]) -> String` — fields with tab, `\n`, `\r` or `"` are wrapped in `"` with `""` escaping; rows joined with `\n`, no trailing newline.
- `cache.rs`: `pub struct TableCache` (`Mutex` inside, `Default`): CSV entries LRU 4, sheet entries LRU **1**; key `(canonical path, mtime, len, sheet)`; each entry keeps at most one sort permutation (last `(col, desc, header)`). Methods (all take the resolved `&Path`):
  - `open(&self, path, sheet: usize) -> Result<TableMeta, String>` — checks `MAX_TABLE_BYTES` first (`TOO_LARGE`); `.tsv` → tab; `.csv` → sniff; `.xlsx .xlsm .xls .ods` → sheet.
  - `page(&self, path, view: &ViewReq, row_offset: usize, row_limit: usize, col_offset: usize, col_limit: usize) -> Result<Page, String>` — limits over 500 / 200 → `"Permintaan halaman terlalu besar"`; offsets past the end → empty page (not an error).
  - `cell(&self, path, sheet, row: u32 /* record */, col) -> Result<CellDetail, String>`.
  - `search(&self, path, view, query: &str) -> Result<SearchHits, String>` (cap 10 000).
  - `copy(&self, path, view, rows: (usize, usize), cols: (usize, usize)) -> Result<String, String>` — inclusive display ranges; > 1 000 000 cells or > 8 MiB → `"Seleksi terlalu besar untuk disalin"`.
  - `origin_rows(&self, path, view, from: usize, to: usize) -> Result<Vec<u32>, String>` — > 100 000 rows → `"Seleksi terlalu besar"`.
- Commands in `commands.rs`, each `root_of` + `crate::fs::safe::resolve` + `spawn_blocking`: `table_open(root, rel, sheet)`, `table_page(root, rel, view, row_offset, row_limit, col_offset, col_limit)`, `table_cell(root, rel, sheet, row, col)`, `table_search(root, rel, view, query)`, `table_copy(root, rel, view, row_from, row_to, col_from, col_to)`, `table_origin_rows(root, rel, view, from, to)`.
- TS wrappers in `api.ts`: `tableOpen`, `tablePage`, `tableCell`, `tableSearch`, `tableCopy`, `tableOriginRows` with the types above (`TableMeta`, `TableViewReq`, `TablePage`, `CellDetail`, `SearchHits`).

- [ ] **Step 1: Failing tests** (`ops.rs`, `cache.rs`)

```rust
#[test] fn compare_is_numeric_aware() {
    assert_eq!(compare_cells("9", "10"), Ordering::Less);
    assert_eq!(compare_cells("b", "A"), Ordering::Greater);
    assert_eq!(compare_cells("2", "x"), Ordering::Less); // numbers before text
}
#[test] fn sort_keeps_header_and_puts_empty_last() {
    // CSV "h\n3\n\"\"\n1\n2\n" (record 2 is one quoted empty field; the csv crate skips blank lines) header=true: asc perm == [3,4,1,2]; desc == [1,4,3,2]
}
#[test] fn tsv_quotes_special_fields() {
    assert_eq!(to_tsv(&[vec!["a".into(), "b\tc".into()], vec!["say \"hi\"".into(), "x\ny".into()]]),
               "a\t\"b\tc\"\n\"say \"\"hi\"\"\"\t\"x\ny\"");
}
#[test] fn page_windows_both_axes() { /* 10×10 CSV: page(view, 2, 3, 4, 2) → rows [2,3,4], cells 3×2 starting at E3 */ }
#[test] fn page_header_and_sort_map_rows() { /* header=true, sort col 0 asc → page.rows are original record indices, page.header == Some(row 0 window) */ }
#[test] fn rejects_big_requests_and_files() {
    // row_limit 501 → Err("Permintaan halaman terlalu besar"); sparse 51 MB file (set_len) → open Err(TOO_LARGE)
}
#[test] fn changed_file_reparses() { /* open (3 rows), rewrite with 5 rows + bump mtime → open().rows == 5; shorter file → page past end == empty */ }
#[test] fn search_order_and_cap() { /* hits sorted by display row under sort; 20 000 matches → total 20 000, hits.len() 10 000, capped */ }
#[test] fn copy_refuses_huge_selection() { /* 1 001 × 1 000 cells → Err("Seleksi terlalu besar untuk disalin") */ }
#[test] fn sheet_cache_holds_one_sheet() { /* open sheet 0 then sheet 1 of an xlsx → internal sheet LRU len == 1 */ }
#[test] #[ignore] fn perf_million_rows() {
    // 1 000 000 × 8 CSV in tmp (≈ 40 MB) + 2 000 × 200 xlsx via rust_xlsxwriter.
    // open CSV < 3 s; 20 random pages (200×50) median < 50 ms; sorted page median < 50 ms after sort_perm;
    // xlsx: open < 3 s, page median < 50 ms. Print timings.
}
```

- [ ] **Step 2: Run, expect FAIL** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib fs::table`
- [ ] **Step 3: Implement** `ops.rs`, `cache.rs`, types, commands, `lib.rs` registration (`.manage(crate::fs::table::cache::TableCache::default())`), TS wrappers/types.
- [ ] **Step 4: Run, expect PASS** (same command; the perf test stays ignored here).
- [ ] **Step 5: Commit** — `git add src src-tauri && git commit -m "feat: windowed table commands with sort, search and copy"`

---

### Task 4: Grid logic — windowing, page cache, selection, references (pure)

**Files:**
- Create: `src/lib/table-grid.ts`, `src/lib/table-grid.test.ts`

**Interfaces:**
- Constants: `ROW_H = 24`, `HEADER_H = 26`, `DEFAULT_COL_W = 120`, `MIN_COL_W = 60`, `MAX_COL_W = 800`, `OVERSCAN = { rows: 8, cols: 3 }`, `PAGE_ROWS = 200`, `PAGE_COLS = 50`, `MAX_PAGES = 20`.
- `colName(i: number): string` — 0 → `A`, 25 → `Z`, 26 → `AA`, 701 → `ZZ`, 702 → `AAA`.
- `class ColumnLayout { constructor(count: number, widths: ReadonlyMap<number, number>); x(i: number): number; width(i: number): number; total: number; indexAt(px: number): number }` — prefix sums, binary search; widths clamped to `[MIN_COL_W, MAX_COL_W]`.
- `type Win = { r0: number; r1: number; c0: number; c1: number }` (half-open).
- `visibleWindow(scrollTop: number, scrollLeft: number, viewW: number, viewH: number, rowCount: number, cols: ColumnLayout): Win` — `viewW`/`viewH` = cell body area (without sticky header row and row-number gutter); `r0 = floor(scrollTop / ROW_H) - 8`, `r1 = ceil((scrollTop + viewH) / ROW_H) + 8`, `c0 = indexAt(scrollLeft) - 3`, `c1 = indexAt(scrollLeft + viewW - 1) + 1 + 3`; all clamped to `[0, count]`.
- `pageKeys(win: Win): string[]` — `"<pr>:<pc>"` for every `PAGE_ROWS × PAGE_COLS` page the window touches.
- `class PageCache<T> { constructor(max = MAX_PAGES); get(k: string): T | undefined /* refreshes recency */; set(k: string, v: T): void /* evicts LRU */; clear(): void; get size(): number }`.
- `type Sel = { anchor: [number, number]; head: [number, number] }`; `selRect(s: Sel): Win` (inclusive → half-open); `extendSel(s: Sel, cell: [number, number]): Sel`; `clampSel(s: Sel | null, rows: number, cols: number): Sel | null` (null when the table is empty).
- `rowRuns(rows: number[]): [number, number][]` — sorts, dedupes, merges consecutive.
- `tableRef(o: { kind: 'csv' | 'sheet'; sheet: string; rows: number[] /* 1-based file rows */; c0: number; c1: number /* inclusive */; totalCols: number }): string | null` — CSV: `baris 3–10`, `baris 3, 7–9` (en dash, `, ` between runs), single row `baris 3`, plus ` kolom B–D` / ` kolom B` when not all columns; sheet: `Sheet1!A2:C10`, runs joined with `,` (`Sheet1!A3:C3,A7:C9`), single cell `Sheet1!B4`; sheet names that are not `[A-Za-z0-9_]+` are quoted `'Data 2026'!A1` (`'` doubled); more than 20 runs → `null`.
- `previewCells(page: (r: number, c: number) => string | undefined, rect: Win): string[][]` — at most 6 × 6, each cell cut to 40 chars + `…`, missing cell → `''`.

- [ ] **Step 1: Failing tests**

```ts
test('column letters', () => {
  expect([0, 25, 26, 701, 702].map(colName)).toEqual(['A', 'Z', 'AA', 'ZZ', 'AAA']);
});
test('window has overscan and is clamped', () => {
  const cols = new ColumnLayout(200, new Map());
  expect(visibleWindow(0, 0, 1200, 600, 1_000_000, cols)).toEqual({ r0: 0, r1: 33, c0: 0, c1: 13 });
  const w = visibleWindow(24 * 999_990, 0, 1200, 600, 1_000_000, cols);
  expect(w.r1).toBe(1_000_000);
});
test('DOM budget at 1080p stays under 3000 cells even with narrowest columns', () => {
  const narrow = new ColumnLayout(16384, new Map(Array.from({ length: 16384 }, (_, i) => [i, 10])));
  const w = visibleWindow(5000, 5000, 1920, 1080, 1_000_000, narrow);
  expect((w.r1 - w.r0) * (w.c1 - w.c0)).toBeLessThan(3000);
});
test('page cache is LRU-bounded', () => {
  const c = new PageCache<number>(2); c.set('a', 1); c.set('b', 2); c.get('a'); c.set('c', 3);
  expect([c.get('a'), c.get('b'), c.get('c'), c.size]).toEqual([1, undefined, 3, 2]);
});
test('page keys cover the window only', () => {
  expect(pageKeys({ r0: 190, r1: 210, c0: 0, c1: 10 })).toEqual(['0:0', '1:0']);
});
test('references', () => {
  expect(tableRef({ kind: 'csv', sheet: '', rows: [3, 4, 5, 6, 7, 8, 9, 10], c0: 0, c1: 4, totalCols: 5 })).toBe('baris 3–10');
  expect(tableRef({ kind: 'csv', sheet: '', rows: [9, 3, 7, 8], c0: 1, c1: 3, totalCols: 5 })).toBe('baris 3, 7–9 kolom B–D');
  expect(tableRef({ kind: 'sheet', sheet: 'Sheet1', rows: [2, 3, 4, 5, 6, 7, 8, 9, 10], c0: 0, c1: 2, totalCols: 9 })).toBe('Sheet1!A2:C10');
  expect(tableRef({ kind: 'sheet', sheet: 'Data 2026', rows: [4], c0: 1, c1: 1, totalCols: 9 })).toBe("'Data 2026'!B4");
  expect(tableRef({ kind: 'sheet', sheet: 'S', rows: Array.from({ length: 21 }, (_, i) => i * 2 + 1), c0: 0, c1: 0, totalCols: 1 })).toBeNull();
});
test('selection clamps after a reload shrinks the table', () => {
  expect(clampSel({ anchor: [2, 1], head: [50, 9] }, 10, 4)).toEqual({ anchor: [2, 1], head: [9, 3] });
  expect(clampSel({ anchor: [0, 0], head: [0, 0] }, 0, 0)).toBeNull();
});
```

- [ ] **Step 2: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/table-grid.test.ts`
- [ ] **Step 3: Implement** `table-grid.ts`.
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Commit** — `git add src/lib/table-grid.ts src/lib/table-grid.test.ts && git commit -m "feat: table grid windowing, page cache and range references"`

---

### Task 5: `TableView.svelte` — virtual grid in the viewer

**Files:**
- Create: `src/components/TableView.svelte`
- Modify: `src/lib/viewer-state.ts` (+ `viewer-state.test.ts`), `src/lib/lazy.ts`, `src/components/ViewerPane.svelte`

**Interfaces:**
- `viewer-state.ts`: `ViewerTab.mode` gains `'table'`; `export const TABLE_EXT = /\.(csv|tsv|xlsx|xlsm|xls|ods)$/i`; `newTab` gives `'table'` for those; `export function isRawable(rel: string): boolean` (csv/tsv only).
- `lazy.ts`: `export const loadTableView = lazyComponent(() => import('../components/TableView.svelte'));`
- `TableView.svelte` props: `{ root: string; rel: string; scroll: number; onScroll: (top: number) => void; onRaw: () => void }`; exported methods: `mentionInfo(): { suffix: string; preview: string[][]; rowNames: string[]; colNames: string[]; include: () => Promise<string> } | null` (null = no selection → whole-file mention; throws `Error` with the toast text when `tableRef` returns null), `pointAtSelection(): { x: number; y: number } | null`.
- Behaviour:
  - On mount and on `onFileChanged` for `(root, rel)`: `tableOpen` → meta; clear `PageCache`; refetch visible pages; keep `scrollTop/scrollLeft`; `clampSel`. `removed` → the existing banner text `File dihapus dari disk`.
  - Layout: one scroll container; a spacer sized `cols.total × rowCount * ROW_H`; sticky top header (column letters, or header-row text with the letter as tooltip when "Baris pertama = header" is on), sticky left row-number gutter (original record number + 1), sticky corner. Only cells in `visibleWindow` are rendered, keyed by `r:c`, absolutely positioned. Scroll handler only updates `scrollTop/Left` in `requestAnimationFrame`.
  - Fetching: for each missing key in `pageKeys(win)` call `tablePage` once (in-flight set); a response whose key is no longer in `pageKeys(currentWin)` is stored in the cache but triggers no re-render; a response from an older `generation` (bumped on reload/sort/header/sheet change) is dropped.
  - Toolbar (one row above the grid): checkbox **Baris pertama = header** (default on for CSV/TSV, off for sheets; per tab, not persisted), for CSV/TSV a button **Lihat mentah** (`onRaw`) and info text `Pemisah ; · Latin-1` (only the non-default parts), search field on `Ctrl+F` with placeholder **Cari di sheet…**, counter `<i> dari <n>` / `Tidak ditemukan` / `<n>+` when capped, Enter/Shift+Enter next/previous, `Esc` closes.
  - Sheet tabs at the bottom (sheets only), click → `tableOpen(root, rel, i)`; tab names never truncated (horizontal scroll).
  - Column resize: drag the right edge of a header cell; widths in a per-tab `Map` (not persisted); double-click edge → `DEFAULT_COL_W`.
  - Sort: hover button in each header cell + header context menu (`openMenu`) with **Urutkan naik**, **Urutkan turun**, **Urutan asli**; active sort shows `ArrowUp01Icon` / `ArrowDown01Icon`.
  - Selection: click cell; Shift+click extends; drag extends (auto-scroll at edges); click header letter = whole column, row number = whole row, corner = all; keyboard per Global Constraints.
  - `Ctrl+C` → `tableCopy` → clipboard (`writeText` from the clipboard plugin) → toast `Disalin <n> sel`; error text as toast.
  - Status line: `A2:C10 · 27 sel` (sheet) or `baris 2–10 · 27 sel` (CSV); for a single sheet cell, `tableCell` (debounced 100 ms) and when `formula` exists show `Rumus: =SUM(B2:B9)`. Truncated CSV → notice `Hanya 10.000.000 baris pertama yang ditampilkan`.
  - Errors from `tableOpen` (incl. `TOO_LARGE`) shown as a banner; CSV/TSV banners include the **Lihat mentah** button.
- `ViewerPane.svelte`: when `tab.mode === 'table'` render the lazily loaded `TableView` (`{#await loadTableView()}` with `Memuat…`); `onRaw` → `setMode(..., 'code')`. For a CSV/TSV tab in `'code'` mode show a small **Lihat tabel** button in the path header row → `setMode(..., 'table')`.

- [ ] **Step 1: Failing tests** (`viewer-state.test.ts`)

```ts
test('table files open in table mode; raw toggle only for csv/tsv', () => {
  const s = openFile(EMPTY_VIEWER, '/r', 'data/laporan.xlsx');
  expect(s.groups[0].tabs[0].mode).toBe('table');
  expect(openFile(EMPTY_VIEWER, '/r', 'a.TSV').groups[0].tabs[0].mode).toBe('table');
  expect([isRawable('a.csv'), isRawable('a.tsv'), isRawable('a.ods')]).toEqual([true, true, false]);
});
```

- [ ] **Step 2: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/viewer-state.test.ts`
- [ ] **Step 3: Implement** viewer-state change, `loadTableView`, `TableView.svelte`, `ViewerPane` wiring.
- [ ] **Step 4: Run, expect PASS**; then `<ws>/run/heavy pnpm exec vitest run src/lib` (no regressions).
- [ ] **Step 5: Manual check (dev build)** — open a 100 000-row CSV generated into a test space folder; in devtools `document.querySelectorAll('[data-cell]').length` < 3 000 while scrolling; drag-scroll to the bottom shows the last row number; append rows with `printf` → grid grows without losing scroll; `Ctrl+C` on `B2:C4` pastes as 3×2 into a text editor.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: virtual table viewer for CSV and spreadsheets"`

---

### Task 6: Range mention from the table (`Alt+K`) with preview

**Files:**
- Modify: `src/lib/send.ts` (`MentionDraft`), `src/components/ViewerPane.svelte`, `src/components/MentionPopover.svelte`, `src/lib/mention.ts` (+ `mention.test.ts`)

**Interfaces:**
- `MentionDraft` gains `table?: { suffix: string; preview: string[][]; rowNames: string[]; colNames: string[]; include: () => Promise<string> }` (`range` stays `null` for tables).
- `mention.ts`: `export function tableMentionRef(rel: string, suffix: string, fmt: RefFormat, windows: boolean): { text: string; fallback: boolean } | null` — `mentionRef(rel, null, fmt, windows)` + `' '` + `sanitize(suffix)`; null when the path cannot be quoted.
- `ViewerPane.paneKey`: for `mode === 'table'`, `Alt+K` calls `tableView.mentionInfo()`; null → whole-file draft (as today); throw → `toast(e.message)` and no draft; else draft with `table`, `at = tableView.pointAtSelection() ?? anchor(null)`. When sorted, `TableView.mentionInfo` resolves original rows via `tableOriginRows` (unsorted: computed locally) before calling `tableRef`; refusal text: `Rentang terlalu terpecah setelah diurutkan. Kembalikan ke urutan asli dulu.`
- `MentionPopover`: ref = `tableMentionRef` when `draft.table`; below the ref a compact preview table (row names left, column names on top, max 6×6, monospace 11 px, `aria-label="Pratinjau rentang"`); "Sertakan isi baris" for tables is labelled **Sertakan isi sel (TSV)** and uses `draft.table.include()` with lang `tsv`, subject to the existing 64 KB cap and `mentionPolicy`.

- [ ] **Step 1: Failing tests** (`mention.test.ts`)

```ts
test('table mention ref', () => {
  expect(tableMentionRef('data/laporan.xlsx', 'Sheet1!A2:C10', 'path', false)?.text).toBe('data/laporan.xlsx Sheet1!A2:C10');
  expect(tableMentionRef('data.csv', 'baris 3–10', 'at', false)?.text).toBe('@data.csv baris 3–10');
  expect(tableMentionRef('my file.csv', 'baris 2', 'path', false)?.text).toBe("'my file.csv' baris 2");
  expect(tableMentionRef('a.csv', 'baris 2\x1b[31m', 'path', false)?.text).toBe('a.csv baris 2[31m');
});
test('table include goes out as a tsv fence', () => {
  const out = buildMention({ ref: 'a.csv baris 2–3', detail: 'cek', include: { lang: 'tsv', text: 'x\ty\n1\t2' }, mode: 'send', policy: { agent: true, include: true, submit: true } });
  expect(out.text).toBe('a.csv baris 2–3\n```tsv\nx\ty\n1\t2\n```\ncek');
  expect(out.bracketed).toBe(true);
});
```

- [ ] **Step 2: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/mention.test.ts`
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Manual check** — select `A2:C4` in an xlsx, `Alt+K` → popover shows `laporan.xlsx Sheet1!A2:C4` + 3×3 preview; Enter with detail sends to the last active agent pane; sort by column B desc, select 3 rows → reference lists original rows.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: mention table ranges with preview"`

---

### Task 7: Copy pane/space/tab IDs and agent references

**Files:**
- Create: `src/lib/agent-ref.ts`, `src/lib/agent-ref.test.ts`, `docs/spikes/2026-11-27-p2d-herdr-cli.md`
- Modify: `src/lib/menus.ts` (+ `menus.test.ts`), `src/components/PaneMenuLayer.svelte`, `src/components/Sidebar.svelte`, `src/components/HerdrTabBar.svelte`, `src/App.svelte` (`paletteExtra`), `src/components/MentionPopover.svelte`

**Interfaces:**
- Spike (record in `docs/spikes/2026-11-27-p2d-herdr-cli.md`, read-only commands only, against a session that is already running; never create, stop or change a session): from a pane of session A run `HERDR_SOCKET_PATH=<socket of B> herdr pane list` and `herdr workspace list` → lists B's panes? Also try `HERDR_SESSION=<B> herdr pane list`. Record `SESSION_SELECT = socket-env | session-env`. If only `HERDR_SESSION` works, use it in `sessionPrefix` instead of the socket (same tests, swap the expected prefix); if neither works, stop and ask.
- `agent-ref.ts`:
  - `export type RefTarget = { kind: 'pane' | 'space' | 'tab'; session: string; socket: string | null; view: SessionView; workspaceId: string; tabId?: string; paneId?: string }`
  - `export function oneLine(s: string | null | undefined): string` — `sanitize`, whitespace runs → one space, trim, max 80 chars + `…`.
  - `export function sessionPrefix(socket: string | null, windows: boolean): string` — POSIX `HERDR_SOCKET_PATH=<shellQuote(socket)> `; Windows always single-quoted for PowerShell: `$env:HERDR_SOCKET_PATH='<socket, ' doubled>'; ` (null from `WIN_UNQUOTABLE` → `''`); `''` when socket is null or quoting fails.
  - `export function readCommands(paneId: string, agent: boolean, prefix: string): string[]` — `herdr pane read <id> --source recent-unwrapped --lines 120`; agent panes first add `herdr agent get <id>` and `herdr agent read <id> --source recent-unwrapped --lines 120` instead of `pane read`.
  - `export function sendCommands(paneId: string, agent: boolean, prefix: string): string[]` — agent: `herdr agent prompt <id> '<pesan>' --wait --timeout 120000`; shell: `herdr pane run <id> '<perintah>'`.
  - `export function agentReference(t: RefTarget, variant: 'read' | 'send', windows: boolean): string` — exact shape:

```
Referensi herdr / herdr reference
Session: <session>
Space: <wid> "<space label>" · Folder: <space path or '-'>
Tab: <tid> "<tab label or Tab n>"                      (pane/tab targets only)
Pane: <pid> "<pane name>" · agent: <agent or '-'> · status: <status>   (one line per pane; space/tab targets list every pane, max 12, then "… dan <n> pane lain / and <n> more")
Mode: baca saja — jangan kirim input / read only — do not send input
   or: bisa kirim — kirim hanya bila diminta / may send — only when asked
Perintah / Commands:
<prefix>herdr workspace get <wid>
<prefix>herdr pane list --workspace <wid>
<read commands per listed pane>
<send commands per listed pane — 'send' variant only>
```
  Pane name = `paneLabel(...).name`; folder = `spacePath(view, ws)`; every label through `oneLine`.
- `menus.ts`: `paneMenu` adds after `copyScreen`: `{ id: 'copyPaneId', label: 'Salin ID pane' }`, `{ id: 'copySpaceId', label: 'Salin ID space' }`, `{ id: 'agentRef', label: 'Salin referensi untuk agent', children: [{ id: 'agentRef:read', label: 'Baca saja' }, { id: 'agentRef:send', label: 'Bisa kirim' }] }`. `spaceMenu` adds after `copyPath`: `copySpaceId` + `agentRef` (same children). `herdrTabMenu` adds before the separator: `{ id: 'copyTabId', label: 'Salin ID tab' }` + `agentRef`.
- Shared helper in `agent-ref.ts`: `export async function copyId(id: string): Promise<void>` (clipboard plugin `writeText`, toast `ID disalin: <id>`) and `export async function copyAgentRef(t: RefTarget, variant: 'read' | 'send'): Promise<void>` (toast `Referensi agent disalin`); socket from the `sessions` store (`SessionInfo.socket`).
- Palette (`paletteExtra`, via `actionItem`): `Salin ID pane`, `Salin ID space`, `Salin referensi untuk agent (baca saja)`, `Salin referensi untuk agent (bisa kirim)` — focused pane / focused space of the active session; none → toast `Tidak ada pane yang aktif`.
- `MentionPopover`: a 16 px `Copy01Icon` button after the target `<select>`, `aria-label="Salin ID pane"`, `title="Salin ID pane (<id>)"`, calls `copyId(target.paneId)`; hidden when there is no target.

- [ ] **Step 1: Spike** — run the read-only checks above; write the doc with the chosen `SESSION_SELECT`.
- [ ] **Step 2: Failing tests** (`agent-ref.test.ts`, `menus.test.ts`; fixture view built inline: session `work`, space `w2` "api-server" at `/path/to/api-server`, tab `w2:t1`, panes `w2:p1` (agent `claude`, label `"fix\x1b[31m\nlogin"`) and `w2:p2` (shell))

```ts
test('one line labels', () => expect(oneLine('fix\x1b[31m\nlogin')).toBe('fix[31m login'));
test('socket prefix is quoted per OS', () => {
  expect(sessionPrefix('/tmp/herdr sessions/work/herdr.sock', false)).toBe("HERDR_SOCKET_PATH='/tmp/herdr sessions/work/herdr.sock' ");
  expect(sessionPrefix('\\\\.\\pipe\\herdr-work', true)).toBe("$env:HERDR_SOCKET_PATH='\\\\.\\pipe\\herdr-work'; ");
  expect(sessionPrefix(null, false)).toBe('');
});
test('read-only pane reference has no input commands', () => {
  const t = agentReference({ kind: 'pane', session: 'work', socket: '/s/work.sock', view, workspaceId: 'w2', tabId: 'w2:t1', paneId: 'w2:p1' }, 'read', false);
  expect(t).toContain('Pane: w2:p1 "fix[31m login" · agent: claude');
  expect(t).toContain('HERDR_SOCKET_PATH=/s/work.sock herdr agent read w2:p1 --source recent-unwrapped --lines 120');
  expect(t).toMatch(/baca saja/);
  expect(t).not.toMatch(/prompt|pane run|send-/);
});
test('send variant adds prompt for agents and run for shells', () => {
  const t = agentReference({ kind: 'space', session: 'work', socket: '/s/work.sock', view, workspaceId: 'w2' }, 'send', false);
  expect(t).toContain("herdr agent prompt w2:p1 '<pesan>' --wait --timeout 120000");
  expect(t).toContain("herdr pane run w2:p2 '<perintah>'");
  expect(t).toContain('herdr pane list --workspace w2');
});
test('space reference caps the pane list at 12', () => { /* 15 panes → 12 "Pane:" lines + "… dan 3 pane lain / and 3 more" */ });
test('menus carry the copy items', () => {
  const ids = (m: MenuModel) => m.items.flatMap((i) => ('label' in i ? [i.id, ...(i.children?.map((c) => c.id) ?? [])] : []));
  expect(ids(paneMenu(pane, ctx))).toEqual(expect.arrayContaining(['copyPaneId', 'copySpaceId', 'agentRef:read', 'agentRef:send']));
  expect(ids(spaceMenu(ws, { branch: null, favorite: false, colorIndex: null }))).toEqual(expect.arrayContaining(['copySpaceId', 'agentRef:send']));
  expect(ids(herdrTabMenu(tab))).toEqual(expect.arrayContaining(['copyTabId', 'agentRef:read']));
});
```

- [ ] **Step 3: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/agent-ref.test.ts src/lib/menus.test.ts`
- [ ] **Step 4: Implement** `agent-ref.ts`, menu items, dispatch in `PaneMenuLayer.pick`, `Sidebar.onSpacePick`, `HerdrTabBar.onContextMenu`, palette entries, popover button.
- [ ] **Step 5: Run, expect PASS.**
- [ ] **Step 6: Manual check** — copy "Bisa kirim" from a pane in session A, paste into an agent in session B, ask it to read the other pane: the read command returns that pane's text.
- [ ] **Step 7: Commit** — `git add src docs/spikes && git commit -m "feat: copy pane and space IDs and agent references"`

---

### Task 8: Notification inbox — backend store, recording, commands

**Files:**
- Create: `src-tauri/src/inbox/mod.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/app/registry.rs` (`Notifier` trait + `notify_transitions`), `src-tauri/src/app/registry_tests.rs` (fake notifier), `src-tauri/src/app/mod.rs` (desktop notifiers), `src-tauri/src/reminders/scheduler.rs`, `src-tauri/src/control/handler.rs`, `src-tauri/src/queue/scheduler.rs`, `src-tauri/src/app/commands.rs`, `src/lib/api.ts`

**Interfaces:**
- `inbox/mod.rs`:
  - `pub const INBOX_FILE: &str = "notifications.json"; pub const INBOX_CAP: usize = 200; pub const EV_INBOX: &str = "inbox-changed";`
  - `pub enum EntryKind { AgentDone, AgentBlocked, Reminder, ReminderMissed, Alert, Limit, QueueDone, QueueFailed, Message }` (serde camelCase).
  - `pub struct NewEntry { pub kind: EntryKind, pub title: String, pub body: String, pub place: Option<String> /* "session › space" */, pub target: Option<FocusTarget> }`
  - `pub struct Entry { pub id: String, pub at: chrono::DateTime<chrono::Local>, pub kind: EntryKind, pub title: String, pub body: String, pub place: Option<String>, pub target: Option<FocusTarget>, pub read: bool }` (camelCase).
  - `pub struct InboxFile { pub version: u32, pub entries: Vec<Entry> }` — `Default` = version 1, empty.
  - `pub struct Inbox { path: PathBuf, emitter: Arc<dyn Emitter>, clock: Arc<dyn Clock> }` with `new(data_dir, emitter) -> Arc<Self>`, `record(&self, e: NewEntry) -> io::Result<Entry>` (id `n` + base36 millis + `-k` on clash; trims to the newest 200; emits `EV_INBOX` with `{ "unread": n, "added": entry }`), `list(&self) -> InboxFile` (wrong version → empty), `mark_read(&self, ids: Option<Vec<String>>) -> io::Result<usize>` (`None` = all; emits), `clear(&self) -> io::Result<()>` (emits).
  - `pub trait InboxSink: Send + Sync { fn record(&self, e: NewEntry); }` implemented for `Inbox` (errors logged to stderr, never panic).
- `registry.rs`: `Notifier::notify(&self, n: AgentNotice)` with `pub struct AgentNotice { pub target: FocusTarget, pub kind: notify::NotifyKind, pub title: String, pub body: String, pub place: String }`; `notify_transitions` builds it after the existing `suppress` check (so suppressed and replayed transitions never reach it).
- `app/mod.rs`: `DesktopNotifier`, `ReminderDesktopNotifier`, `LimitDesktopNotifier` gain `inbox: Arc<dyn InboxSink>` and record before showing: agent → `AgentDone`/`AgentBlocked` with `place` and target; reminder `show` → `Reminder`/`ReminderMissed`, `place` = origin session, target = `reminder_target(r)`; `plain` → `Alert`; `limit_reached` → `Limit`.
- `reminders/scheduler.rs`: `pub fn notify_message(&self, title: &str, body: &str)` = record `Message` through the notifier, then `plain`; `control/handler.rs` `Request::Notify` calls `notify_message`.
- `queue/scheduler.rs`: `QueueService::set_inbox(&self, sink: Arc<dyn InboxSink>)`; on the transition to `TaskState::Done` record `QueueDone` (title `Task antrian selesai`, body = task title, place = `session`); the existing "Task antrian gagal" alert is recorded by the `Alert` path — change its kind to `QueueFailed` by calling a new `MemoryNotifier::alert_kind(&self, kind: EntryKind, title, body)` default method that falls back to `alert`.
- Commands: `inbox_list() -> InboxFile`, `inbox_mark_read(ids: Option<Vec<String>>) -> usize`, `inbox_clear()`. TS: `inboxList`, `inboxMarkRead`, `inboxClear`, `onInboxChanged(cb: (e: { unread: number; added: InboxEntry | null }) => void)`; types `InboxEntry`, `InboxKind` in `types.ts`.

- [ ] **Step 1: Failing tests** (`inbox/mod.rs`, `registry_tests.rs`)

```rust
#[test] fn caps_at_200_newest_kept() { /* record 205 → list().entries.len() == 200, first title == "t5", last == "t204" */ }
#[test] fn unread_and_mark_read() { /* 3 records → unread 3; mark_read(Some([id0])) → 2; mark_read(None) → 0; emitted EV_INBOX unread values [1,2,3,2,0] */ }
#[test] fn persists_and_tolerates_corruption() {
    /* record, new Inbox on same dir → same entries; write "{oops" → list() empty and a *.corrupt-* file exists;
       write {"version":2,"entries":[...]} → list() empty */
}
#[test] fn clear_empties_file() { /* record 2, clear → list empty, emitted unread 0 */ }
// registry_tests.rs
#[test] fn replayed_snapshot_adds_no_notice() { /* first snapshot with agent already Done → fake notifier got 0 notices; Working → Done later → 1 notice with place "s › space" */ }
#[test] fn suppressed_transition_adds_no_notice() { /* window focused + pane visible → 0 notices */ }
```

- [ ] **Step 2: Run, expect FAIL** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib inbox:: app::registry`
- [ ] **Step 3: Implement**; wire `Inbox::new(&data_dir, …)` in `lib.rs` before the notifiers, `app.manage(inbox.clone())`, pass it to the three notifiers and `queue.set_inbox`.
- [ ] **Step 4: Run, expect PASS**; also `--lib reminders:: queue:: control::` (no regressions).
- [ ] **Step 5: Commit** — `git add src src-tauri && git commit -m "feat: notification inbox fed by the desktop notifiers"`

---

### Task 9: Notification center UI — bell, panel, palette

**Files:**
- Create: `src/lib/inbox.ts`, `src/lib/inbox.test.ts`, `src/components/NotificationCenter.svelte`
- Modify: `src/components/SessionTabs.svelte`, `src/lib/stores.ts`, `src/lib/lazy.ts`, `src/App.svelte` (listener, `paletteExtra`)

**Interfaces:**
- `inbox.ts`:
  - `export const inbox = writable<InboxEntry[]>([])`, `export const inboxUnread = derived(inbox, unreadCount)`.
  - `export function unreadCount(list: InboxEntry[]): number`
  - `export function applyAdded(list: InboxEntry[], e: InboxEntry, cap = 200): InboxEntry[]` — append unless the id exists, drop oldest past cap.
  - `export function relTime(at: string, now: Date): string` — `< 60 s` → `baru saja`; `< 60 min` → `<n> mnt lalu`; same day → `<n> jam lalu`; previous calendar day → `kemarin`; else `27 Nov` (Indonesian month abbreviations as in Plan 2c `format_id`).
  - `export function iconFor(kind: InboxKind): IconSvgObject` — Hugeicons: agent done → `CheckmarkCircle02Icon`, blocked → `AlertCircleIcon`, reminders → `AlarmClockIcon`, alert/limit → `Alert02Icon`, queue → `TaskDone01Icon`/`TaskRemove01Icon`, message → `Message01Icon` (names verified in `@hugeicons/core-free-icons` 4.4.0; the test asserts each kind maps to a defined icon).
  - `export async function initInbox(): Promise<() => void>` — `inboxList()` once, then `onInboxChanged` → `applyAdded` (or reload the list when `added` is null).
- `NotificationCenter.svelte` (lazy via `loadNotificationCenter`): dropdown anchored under the bell, `role="dialog"`, `aria-label="Notifikasi"`; list newest first: icon, title (bold when unread), body (wrapped, never truncated), `place` (dim), `relTime` (refreshed every 60 s only while open); header buttons **Tandai semua dibaca**, **Hapus semua** (confirm via `askConfirm`, title `Hapus semua notifikasi?`); empty state `Belum ada notifikasi`. Opening the panel and every `added` while it is open call `inboxMarkRead(<ids now shown>)`. Click on an entry with `target` → `jumpToAgent({ session: target.name, workspaceId: target.workspaceId, paneId: target.paneId })` and close; without target → nothing more. `Esc` closes and returns focus to the bell.
- `SessionTabs.svelte`: bell button (`Notification03Icon`, 18 px) placed on the sidebar's side of the bar (same rule the sidebar toggle uses for mirroring), `aria-label="Notifikasi (<n> belum dibaca)"`, badge with the count (`99+` above 99), hidden at 0.
- Palette: `actionItem('openInbox', 'Buka notifikasi', …)` in `paletteExtra`.

- [ ] **Step 1: Failing tests** (`inbox.test.ts`; `entry(id, read = false)` is a local helper building a minimal `InboxEntry`)

```ts
test('applyAdded dedupes and caps', () => {
  const list = Array.from({ length: 200 }, (_, i) => entry(`n${i}`));
  const next = applyAdded(list, entry('n200'));
  expect(next.length).toBe(200); expect(next[0].id).toBe('n1'); expect(applyAdded(next, entry('n200')).length).toBe(200);
});
test('unread count', () => expect(unreadCount([entry('a', false), entry('b', true)])).toBe(1));
test('relative time', () => {
  const now = new Date('2026-11-27T10:00:00');
  expect(relTime('2026-11-27T09:59:30', now)).toBe('baru saja');
  expect(relTime('2026-11-27T09:55:00', now)).toBe('5 mnt lalu');
  expect(relTime('2026-11-27T07:00:00', now)).toBe('3 jam lalu');
  expect(relTime('2026-11-26T22:00:00', now)).toBe('kemarin');
  expect(relTime('2026-11-20T09:00:00', now)).toBe('20 Nov');
});
test('every kind has an icon', () => {
  for (const k of ['agentDone', 'agentBlocked', 'reminder', 'reminderMissed', 'alert', 'limit', 'queueDone', 'queueFailed', 'message'] as const)
    expect(iconFor(k)).toBeDefined();
});
```

- [ ] **Step 2: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/inbox.test.ts`
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Manual check** — background agent finishes → badge 1; open panel → badge 0; click entry → session/space/pane focused; mirror layout → bell moves with the sidebar side; restart app → history kept.
- [ ] **Step 6: Commit** — `git add src && git commit -m "feat: in-app notification center"`

---

### Task 10: Minimize the terminal while reading files

**Files:**
- Modify: `src/lib/panels.ts` (+ `panels.test.ts`), `src/lib/shortcuts.ts` (+ `shortcuts.test.ts`), `src/lib/stores.ts`, `src/lib/api.ts` + `src-tauri/src/app/persist.rs` (`terminal_minimized`), `src/components/TerminalHost.svelte`, `src/App.svelte`, `src/components/ViewerPane.svelte`

**Interfaces:**
- `panels.ts`:
  - `export function terminalMinimized(pref: boolean, viewerTabs: number): boolean` — `pref && viewerTabs > 0`.
  - `export function nextTerminalPref(pref: boolean, prevTabs: number, tabs: number): boolean` — `false` when `tabs === 0` (auto-restore on closing the last viewer tab), else `pref`.
  - `export function canFit(o: { visible: boolean; minimized: boolean; w: number; h: number }): boolean` — `visible && !minimized && w > 0 && h > 0`.
- `shortcuts.ts`: `Action` gains `{ kind: 'toggleTerminal' }`, mapped from `KeyM`.
- `stores.ts`: `terminalMinPref` (writable, persisted via `updatePrefs({ terminalMinimized })`), `terminalMin = derived([terminalMinPref, viewer], …terminalMinimized(pref, tabCount))`, `toggleTerminal()` (no-op + toast `Buka file di penampil dulu` when no viewer tab); an effect in `App.svelte` applies `nextTerminalPref` when the tab count changes.
- `TerminalHost.svelte`: new prop `minimized: boolean`. `apply()` returns early unless `canFit({ visible, minimized, w, h })`; when `minimized` turns true, `clearTimeout(resizeTimer)` (a pending `pty_resize` is dropped); when it turns false, `apply()` once in `requestAnimationFrame` and focus the terminal. The ResizeObserver keeps running but has no effect while minimized.
- `App.svelte`: `<main class:minimized={$terminalMin}>` — minimized: `flex: 0 0 22px`, `.terminals` kept in the DOM with `visibility: hidden` and its last width (`min-width` from the last size) inside `overflow: hidden`, so xterm's DOM keeps its size; a strip button (`aria-label="Tampilkan terminal (<space>)"`) shows the active space name in vertical writing mode (full text, wraps, never cut) + agent status dot (same marker classes as the sidebar strip). The viewer section uses `flex: 1` instead of `viewerW` while minimized. On minimize, focus moves to the active viewer tab; on restore, to the terminal. Shortcut handler and palette (`Kecilkan terminal` / `Tampilkan terminal`, only when a viewer tab is open) call `toggleTerminal()`.
- `ViewerPane.svelte`: toggle button next to the split button, label/title **Kecilkan terminal** / **Tampilkan terminal** (`Minimize01Icon` / `Maximize01Icon`).
- Mention target: unchanged (`lastActivePane` is not touched by minimize/restore; `markPendingClick` is not called by the strip).

- [ ] **Step 1: Failing tests**

```ts
// panels.test.ts
test('minimize only with viewer tabs; last tab close restores', () => {
  expect(terminalMinimized(true, 0)).toBe(false);
  expect(terminalMinimized(true, 2)).toBe(true);
  expect(nextTerminalPref(true, 1, 0)).toBe(false);
  expect(nextTerminalPref(true, 2, 1)).toBe(true);
});
test('no fit while minimized or hidden', () => {
  expect(canFit({ visible: true, minimized: true, w: 800, h: 600 })).toBe(false);
  expect(canFit({ visible: false, minimized: false, w: 800, h: 600 })).toBe(false);
  expect(canFit({ visible: true, minimized: false, w: 0, h: 600 })).toBe(false);
  expect(canFit({ visible: true, minimized: false, w: 800, h: 600 })).toBe(true);
});
// shortcuts.test.ts
test('Ctrl+Shift+M toggles the terminal', () => {
  expect(matchShortcut({ key: 'M', code: 'KeyM', ctrlKey: true, shiftKey: true, altKey: false, metaKey: false }, 'other')).toEqual({ kind: 'toggleTerminal' });
  expect(matchShortcut({ key: 'M', code: 'KeyM', ctrlKey: false, shiftKey: true, altKey: false, metaKey: true }, 'mac')).toEqual({ kind: 'toggleTerminal' });
});
```
```rust
#[test] fn persisted_terminal_minimized_defaults_false() { /* old prefs JSON without the field → false; round-trip true */ }
```

- [ ] **Step 2: Run, expect FAIL** — `<ws>/run/heavy pnpm exec vitest run src/lib/panels.test.ts src/lib/shortcuts.test.ts`; `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib app::persist`
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Manual check (resize guard)** — attach a TUI client to the same session in another terminal; open a file, `Ctrl+Shift+M`: the TUI's layout does not change and no `pty_resize` appears in the debug log; restore: one resize to the original size; xterm scrollback intact (no remount); `Alt+K` still targets the last active pane; mirrored layout puts the strip on the terminal's side.
- [ ] **Step 6: Commit** — `git add src src-tauri && git commit -m "feat: minimize the terminal while reading files"`

---

### Task 11: Plan 2d final verification

**Files:**
- Modify: `docs/manual-checklist.md`

- [ ] **Step 1: All tests + build (sequential)**

```bash
<ws>/run/heavy pnpm exec vitest run
CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib
CARGO_BUILD_JOBS=2 <ws>/run/heavy pnpm tauri build --debug --no-bundle
```
Expected: PASS, build OK; `ls dist/assets` shows a separate chunk containing `TableView` (the main chunk has no `table-grid` code: `grep -L colName dist/assets/index-*.js`).

- [ ] **Step 2: Release perf test (once)** — `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --release --manifest-path src-tauri/Cargo.toml --lib fs::table::cache::tests::perf_million_rows -- --ignored --nocapture`. Expected: all medians < 50 ms, opens < 3 s; paste the printed timings into the checklist.
- [ ] **Step 3: Manual checklist** — Review Focus 1–5; notification center after an agent finishes in a background tab and after a GUI restart (history kept, unread count right); minimize terminal with a TUI client attached in another terminal (its layout does not reflow); 1 000 000-row CSV and 200-column xlsx in the debug app: fast scroll to the end and right edge without blank flashes > 1 frame, DOM cells < 3 000; `.xls` and `.ods` fixtures open with sheet tabs; mirrored layout (Plan 2a) with a table open. Record per OS in `docs/manual-checklist.md`.
- [ ] **Step 4: Commit** — `git add docs/manual-checklist.md && git commit -m "docs: plan 2d manual checklist"`

---

### Task 12: Sidebar group — multi-select with bulk actions, and sort (spec point 29, user request 2026-11-27)

User's words: "pastiin spacenya bisa dibuatkan 1 tombol buat select, sama 1 tombol buat sort di bagian grupnya yang bisa dibuka tutup itu, … klik kanan buat bulk action". User change (same day, overrides the first brief): no checkboxes and no select-mode button — selection works like a file manager.

**Files:**
- Create: `src/lib/space-select.ts` (+ test), `src/lib/space-sort.ts` (+ test), `src/lib/space-move.ts` (+ test)
- Modify: `src/components/SpaceGroup.svelte`, `src/components/SpaceItem.svelte`, `src/components/Sidebar.svelte`, `src/lib/menus.ts` (+ test), `src/lib/agent-ref.ts`, `src/lib/stores.ts`, `src/lib/api.ts`, `src/theme.css`, `src-tauri/src/app/persist.rs`, `src-tauri/src/app/registry.rs` (+ tests), `docs/manual-checklist.md`

**Behaviour:**
- Selection: `Ctrl+click` (`Cmd+click` on macOS) toggles; `Shift+click` = range from the anchor (same group); plain click = switch space and clear; `Esc` clears. Keys: `Shift+↑/↓` extends, `Ctrl+Space` toggles the focused item, `Alt+Shift+↑/↓` moves the selected block (or the focused item) one step. Selection lives in one group.
- Theme tokens for hover / active / selected / selected+active, all distinct; `aria-selected` on items, `aria-multiselectable` on the list.
- Group header: one "Urutkan" icon button (menu: "Urutan herdr", "Nama A–Z", "Aktivitas terakhir", "Status"); with a selection: "N dipilih" + "×" (aria-label "Batal pilih"). Header buttons do not toggle the group.
- Right-click on a selected item → bulk menu: "Tutup N space", "Hapus N worktree…" (only when all are linked worktrees), "Favoritkan" / "Hapus dari favorit", "Warna" ▸, "Salin ID", "Salin referensi untuk agent" ▸, "Pindah ke atas grup", "Pindah ke bawah grup", "Pindah sebelum" ▸. Reorder items disabled unless the group sort is "Urutan herdr" (title "Ubah urutan ke 'Urutan herdr' dulu"); checkout utama is never a "before" target. Right-click on an unselected item clears the selection and opens the normal menu.
- Reorder = server order: `workspace.move_block {workspace_ids, before_workspace_id|null}`, `workspace.move {workspace_id, insert_index}` for one item; both added to `ALLOWED_METHODS`. No optimistic reorder.
- Sort is a GUI view only, stable, ties keep herdr order, checkout utama stays first; persisted per session + group key (`Persisted.groupSort`, lenient). "Aktivitas terakhir" uses GUI-recorded times of status changes / focus (memory only, no polling).

**Tests:** selection reducer (toggle, range, clear on plain click, extend, prune), header label, bulk-menu enablement (worktree-only removal, counts in labels, reorder disabled when sorted), move computation (block order, before-id for top / bottom / one step, single-item insert index), sort comparators (each mode, main pinned, stable ties), persisted sort parsing (Rust + TS).

- [ ] Verify: `heavy pnpm exec vitest run <paths> --maxWorkers=1`, `heavy pnpm build`, `CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib`; manual rows in `docs/manual-checklist.md`.

---

### Task 13: Smarter terminal path links (spec point 30)

**Files:**
- Modify: `src/lib/term-links.ts` (+test), `src/lib/term-open.ts` (+test), `src/components/TerminalHost.svelte`, `src/components/FileTree.svelte`, `src/components/ExplorerPanel.svelte`, `src/components/CodeView.svelte`, `src/lib/stores.ts`
- Create: `src-tauri/src/app/nav.rs`; Modify: `src-tauri/src/app/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`

- [ ] **Step 1 (priority 0, own commit): OSC 8 links never reach the OS.** xterm `linkHandler` (`allowNonHttpProtocols: true`): `oscTarget(uri)` sorts the URI — `file://` (empty host or `localhost`, percent-decoded, `/C:/` → `C:/`, `#L12-L20`) → same route as a Ctrl+click path; `http(s)` → `openExternal`; anything else → toast "Link tidak didukung". A Ctrl/Cmd press on a hovered link is stopped in the capture phase, so neither herdr nor the pane program sees it. Rust: main window built in `setup` from its config (`"create": false`) with `on_navigation` allowing only the app origin (`is_app_url`) and `on_new_window` → `Deny` (logged). Tests: `oscTarget` cases; `openTerminalLink` routing; `is_app_url`.
- [ ] **Step 2: Agent output formats.** `findPaths` also knows `@path`, `file://` URIs, `:12-20`, `#L12`, `#L12-L20`, ` line 12`; trailing `.,;:)]'"` dropped; linear time (10 000-char adversarial lines < 5 ms).
- [ ] **Step 3: Resolution and routing.** `pathCandidates(path, cwd, root)`: pane cwd first, then the root; bare names against the cwd only; absolute only inside the root. `routeFor(kind)`: file → viewer + reveal, folder → explorer reveal. `revealRequest` store consumed by `FileTree.revealPath(rel)` (expands ancestors, selects, scrolls); the explorer loads lazily when opened.
- [ ] **Step 4: Line ranges.** `pendingJump` carries `lineEnd`; CodeView selects the range (gutter highlight + selection range for `Alt+K`).
- [ ] **Step 5: Hover hint.** "Buka di viewer" / "Tampilkan di explorer" + absolute path (inside the root only); last row's matches cached.
- [ ] **Step 6: Verify** — `<ws>/run/heavy pnpm exec vitest run src/lib/term-links.test.ts src/lib/term-open.test.ts --maxWorkers=1`; `CARGO_BUILD_JOBS=2 <ws>/run/heavy cargo test --manifest-path src-tauri/Cargo.toml --lib app::nav`; `<ws>/run/heavy pnpm build`.

---

### Task 14: Zoom — global UI zoom + independent viewer zoom (spec point 31)

**Files:** `src/lib/zoom.ts` (+test), `src/lib/shortcuts.ts` (+test), `src/App.svelte`, `src/components/TerminalHost.svelte`, `ViewerPane.svelte`, `CodeView.svelte`, `MarkdownView.svelte`, `ImageView.svelte`, `StatusBar.svelte`, `Toast.svelte`, `src-tauri/src/app/persist.rs`, `src-tauri/capabilities/default.json`.

- Steps 50-200 %; `stepZoom`, `sanitizeZoom`, routing by `[data-zoom-viewer]`; `matchZoom` / `matchZoomWheel` in `shortcuts.ts`.
- Global: CSS `zoom` on chrome (`.ui-zoom`, `--ui-scale`), xterm `fontSize = termFontSize(zoom)`; terminal re-fits once (150 ms) through `canFit`, never while minimized.
- Viewer: `--viewer-zoom` on the viewer section; CodeMirror `requestMeasure`, Markdown font-size, image `zoom`; TableView reads the same variable after merge.
- `Persisted.uiZoom` / `viewerZoom` lenient (Rust + TS tests).
- Verification: scoped vitest, `pnpm build`, `cargo test --lib persist`.
- Commit: `feat: global and viewer zoom`

---

### Task 15: "Pasang MCP…" for any agent — detection dialog with checkboxes (spec point 32, user request 2026-11-27)

User's words: "bikin aja tombol traynya umum, biar nanti muncul popper otomatis ngedetect agen, nanti yang available user bisa centang atau non centang".

Today: tray item "Pasang MCP ke Claude Code" runs `claude mcp remove/add --scope user herdr-shell -- <cli> mcp` (src-tauri/src/mcp/mod.rs, app/tray.rs; CLI path chooser `choose_command_path` prefers herdr-shell-cli, AppImage handling). Keep that logic; generalize.

**UI**
- Tray item renamed "Pasang MCP…" (also palette command "Pasang MCP ke agent…"). It shows the main window and opens a dialog "Pasang MCP Herdr Shell".
- The dialog lists supported agents, auto-detected when opened (Rust command `mcp_agents_detect`, runs in spawn_blocking with a 5 s total budget, each probe ≤ 2 s):
  - columns: checkbox, agent name, status: "Terpasang" / "Belum" / "Tidak ditemukan" (CLI not on PATH and no config dir) / "Perlu manual"; detail line (config path or command used).
  - checkbox default = current state (checked if installed); disabled for "Tidak ditemukan".
  - buttons: "Terapkan" (installs checked & not installed, removes unchecked & installed), "Batal"; per-row "Salin konfigurasi" for manual setups (JSON/TOML snippet with the right command path).
- Results per row after apply ("Berhasil" / error text); dialog stays open on errors. Mounted only while open (lightweight).

**Agents (verify each tool's real syntax with `<tool> mcp --help` / `<tool> --help` READ-ONLY on this machine if installed; otherwise use the tool's documented config file format — do NOT install anything):**
- Claude Code: `claude mcp add --scope user herdr-shell -- <cmd> mcp`; detect via `claude mcp get herdr-shell` / `claude mcp list` (existing behaviour, keep remove-before-add).
- OpenAI Codex CLI: prefer `codex mcp add herdr-shell -- <cmd> mcp` / `codex mcp remove herdr-shell` if the installed codex supports it; else edit `~/.codex/config.toml` `[mcp_servers.herdr-shell] command = "<cmd>" args = ["mcp"]`.
- Gemini CLI: `gemini mcp add …` if supported; else `~/.gemini/settings.json` `mcpServers.herdr-shell = { command, args }`.
- opencode: `~/.config/opencode/opencode.json` `mcp.herdr-shell = { type: "local", command: [<cmd>, "mcp"], enabled: true }` (check current schema in its docs/config if present).
- Cursor (cursor-agent): `~/.cursor/mcp.json` `mcpServers.herdr-shell`.
- Others herdr knows (copilot, amp, droid, kiro, cline, kimi, grok, …): show as "Perlu manual" with a generic JSON snippet `{ "mcpServers": { "herdr-shell": { "command": "<cmd>", "args": ["mcp"] } } }` and a short note; no file writes.
Make the agent table data-driven (one struct per agent: id, label, detect fn, install fn, uninstall fn, manual snippet) so adding agents is easy.

**Safety (config files are the user's):**
- Prefer the agent's own CLI (it merges correctly). When editing a file: parse (serde_json / toml_edit — check Cargo.lock for an existing toml crate; if none, use `toml_edit` pinned exactly, minimal features, and justify), modify ONLY our `herdr-shell` entry, preserve everything else incl. comments/order where the format allows (toml_edit preserves), write atomically (tmp + rename) after copying the original to `<file>.herdr-shell.bak` once per apply. Refuse to touch a file that fails to parse (row error "Konfigurasi tidak bisa dibaca — ubah manual"). Never follow symlinks outside $HOME. Windows/macOS home paths via `dirs`.
- Commands run without a shell (argv), CREATE_NO_WINDOW on Windows, with the login-shell PATH resolution already used for `claude` (reuse); timeouts.
- The `<cmd>` path comes from the existing `choose_command_path` (sibling herdr-shell-cli; AppImage rules).

**Tests:** detection parsing per agent (fixtures of config files / CLI outputs), JSON/TOML merge preserving other servers and comments, uninstall removes only our entry, parse-failure refusal, backup created once, data-driven table, frontend dialog reducer (checked vs installed → actions). Integration with real CLIs is manual (checklist rows).
**Files (expected):** src-tauri/src/mcp/agents.rs (new), mcp/mod.rs, app/tray.rs, app/commands.rs, lib.rs, src/components/McpInstallDialog.svelte (new), src/lib/mcp-install.ts (+test), src/lib/palette.ts, api.ts, docs/mcp.md, spec point 32, plan Task 15, docs/manual-checklist.md.
**Verification:** heavy vitest (changed) --maxWorkers=1, heavy pnpm build, `PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib`; Windows compile later by the controller.

- [ ] Verify: `heavy pnpm exec vitest run <paths> --maxWorkers=1`, `heavy pnpm build`, `CARGO_BUILD_JOBS=2 heavy cargo test --manifest-path src-tauri/Cargo.toml --lib`; manual rows in `docs/manual-checklist.md`.

---

### Task 16: Linux render mode and Pengaturan dialog (spec point 33)

**Files:**
- Create: `src-tauri/src/app/render.rs`, `src/lib/settings.ts` (+test), `src/components/SettingsDialog.svelte`
- Modify: `src-tauri/src/main.rs`, `src-tauri/src/app/{persist,tray,commands,mod}.rs`, `src-tauri/src/lib.rs`, `src/lib/{api,stores,lazy,toast}.ts`, `src/App.svelte`, `src/components/SessionTabs.svelte`, `README.md`

- [ ] **Step 1: Backend.** `RenderMode` parse (lenient), `env_to_set(mode, linux, is_set)` (pure; never overrides a user-set var; no-op off Linux), `apply_early` in `main` before Tauri; `Persisted.render_mode`; tray submenu + "Pengaturan…"; commands `app_restart`, `autostart_get/set`, `tray_render_mode`.
- [ ] **Step 2: Frontend.** `settings.ts` model + palette command; lazy `SettingsDialog` (native dialog: focus trap, Esc), gear button in the tab bar end area; restart banner when saved mode differs from launch mode. Zoom rows and the MCP install button are placeholders until those branches merge.
- [ ] **Step 2b: After merging Tasks 14 and 15** — Tampilan shows "Zoom antarmuka" / "Zoom viewer" rows on every OS (render mode stays Linux only); "Pasang MCP ke agent…" closes Pengaturan and opens the MCP dialog; the dialog root carries `.ui-zoom`.
- [ ] **Step 3: Verify** — `cargo test --lib`, `vitest run src/lib/settings.test.ts`, `pnpm build`.
- [ ] **Step 4: Commit.**

### Task 17: Session-scoped "Sedang jalan" and a censored system-wide queue (spec point 34)

**Files:**
- Modify: `src/lib/{queue,agents,navigate}.ts`, `src/components/{QueuePanel,Sidebar,AgentList}.svelte`
- Create: `src/lib/queue-scope.test.ts`, `src/lib/agents.test.ts`

- [x] **Step 1: Tests first** — `scopeQueue` (own/other split, counts, finished-other hidden, global positions and "di depan", head wait, no active session), `queueBadge`, `loadLines`, scoped `slotLines`, `agentsWorkingIn`.
- [x] **Step 2: Implement** pure helpers, `activeWorkingAgents` derived store, panel and sidebar render only.
- [x] **Step 3: Verify** — `vitest run` on the changed tests, `pnpm build`.
- [x] **Step 4: Commit.**
