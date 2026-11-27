//! In-memory table service behind the `table_*` commands: parsed sources per file version,
//! display-row mapping (header, sort), windowed pages, search, copy.
//!
//! Keys are `(canonical path, mtime, len, sheet)`, so a changed file is parsed again on the
//! next request. CSV entries: LRU of 4; spreadsheet entries: LRU of 1 (their CSV comes from
//! the sandboxed converter, `sandbox.rs`). Each entry keeps the last sort permutation.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use super::convert::{SourceStamp, CHANGED};
use super::csv_src::CsvSource;
use super::ops::{self, SearchHits};
use super::sandbox::Converter;
use super::source::{Cell, Source};
use super::{MAX_TABLE_BYTES, TOO_LARGE};

pub const MAX_ROW_LIMIT: usize = 500;
pub const MAX_COL_LIMIT: usize = 200;
pub const SEARCH_CAP: usize = 10_000;
pub const MAX_COPY_CELLS: usize = 1_000_000;
pub const MAX_COPY_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ORIGIN_ROWS: usize = 100_000;
pub const CSV_ENTRIES: usize = 4;
pub const SHEET_ENTRIES: usize = 1;

pub const PAGE_TOO_BIG: &str = "Permintaan halaman terlalu besar";
pub const COPY_TOO_BIG: &str = "Seleksi terlalu besar untuk disalin";
pub const SELECTION_TOO_BIG: &str = "Seleksi terlalu besar";
pub const MAX_QUERY_BYTES: usize = 1024;
pub const QUERY_TOO_LONG: &str = "Teks pencarian terlalu panjang (maks. 1 KB)";
pub const NOT_A_TABLE: &str = "Format file ini tidak dibuka sebagai tabel";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableMeta {
    /// "csv" | "sheet"
    pub kind: String,
    /// Sheet names (empty for CSV).
    pub sheets: Vec<String>,
    pub sheet: usize,
    pub rows: usize,
    pub cols: usize,
    pub delimiter: Option<String>,
    /// "utf-8" | "latin-1" (CSV only).
    pub encoding: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortReq {
    pub col: usize,
    pub desc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewReq {
    pub sheet: usize,
    pub header: bool,
    pub sort: Option<SortReq>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// Original record index of each display row.
    pub rows: Vec<u32>,
    pub cells: Vec<Vec<String>>,
    /// One char per cell (see `Cell::kind`), one string per row.
    pub kinds: Vec<String>,
    /// Record 0 for the column window when `view.header`.
    pub header: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellDetail {
    pub value: String,
    pub formula: Option<String>,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Csv(Option<u8>),
    Sheet,
}

fn kind_of(path: &Path) -> Result<Kind, String> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("tsv") => Ok(Kind::Csv(Some(b'\t'))),
        Some("csv") => Ok(Kind::Csv(None)),
        Some("xlsx" | "xlsm" | "xls" | "ods") => Ok(Kind::Sheet),
        _ => Err(NOT_A_TABLE.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    stamp: SourceStamp,
    sheet: usize,
}

type SortKey = (usize, bool, bool); // (col, desc, header)

struct Entry {
    src: Box<dyn Source>,
    meta: TableMeta,
    sort: Option<(SortKey, Arc<Vec<u32>>)>,
}

/// Display row -> record.
enum Order {
    Plain { first: u32 },
    Perm(Arc<Vec<u32>>),
}

impl Order {
    /// `Err(CHANGED)` for a display row the order does not cover (never panics on a
    /// permutation that no longer matches the file).
    fn record(&self, display: usize) -> Result<u32, String> {
        let r = match self {
            Order::Plain { first } => u32::try_from(display).ok().and_then(|d| d.checked_add(*first)),
            Order::Perm(p) => p.get(display).copied(),
        };
        r.ok_or_else(|| CHANGED.to_string())
    }

    fn records(&self, range: std::ops::Range<usize>) -> Result<Vec<u32>, String> {
        range.map(|i| self.record(i)).collect()
    }
}

impl Entry {
    fn display_rows(&self, header: bool) -> usize {
        self.src.rows().saturating_sub(usize::from(header))
    }

    /// Also the freshness check before any read: `Err(CHANGED)` when the open file was
    /// rewritten in place since it was indexed.
    fn order(&mut self, view: &ViewReq) -> Result<Order, String> {
        self.src.check()?;
        let Some(s) = view.sort else {
            return Ok(Order::Plain { first: u32::from(view.header) });
        };
        let k = (s.col, s.desc, view.header);
        if let Some((have, perm)) = &self.sort
            && *have == k
        {
            return Ok(Order::Perm(perm.clone()));
        }
        let perm = Arc::new(ops::sort_perm(self.src.as_mut(), s.col, s.desc, view.header)?);
        if perm.len() != self.display_rows(view.header) {
            return Err(CHANGED.to_string());
        }
        self.sort = Some((k, perm.clone()));
        Ok(Order::Perm(perm))
    }
}

type Shared = Arc<Mutex<Entry>>;

#[derive(Default)]
struct Inner {
    csv: VecDeque<(Key, Shared)>,
    sheets: VecDeque<(Key, Shared)>,
    /// One gate per key being built, so concurrent requests parse a file only once.
    building: HashMap<Key, Arc<Mutex<()>>>,
}

impl Inner {
    fn lookup(&mut self, key: &Key) -> Option<Shared> {
        for list in [&mut self.csv, &mut self.sheets] {
            if let Some(i) = list.iter().position(|(k, _)| k == key) {
                let item = list.remove(i)?;
                let e = item.1.clone();
                list.push_front(item);
                return Some(e);
            }
        }
        None
    }

    fn insert(&mut self, key: Key, sheet: bool, e: Shared) {
        let (list, cap) =
            if sheet { (&mut self.sheets, SHEET_ENTRIES) } else { (&mut self.csv, CSV_ENTRIES) };
        // an older version of the same file is never used again
        list.retain(|(k, _)| k.path != key.path);
        list.push_front((key, e));
        list.truncate(cap);
    }
}

#[derive(Default)]
struct State {
    inner: Mutex<Inner>,
    /// `None`: `Converter::for_app()`.
    converter: Option<Converter>,
    /// One sandboxed conversion at a time (each child may use up to its memory limit).
    convert_gate: Mutex<()>,
}

/// Shared table service (cheap to clone; managed as Tauri state).
#[derive(Clone, Default)]
pub struct TableCache(Arc<State>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn texts(row: Vec<Cell>) -> Vec<String> {
    row.into_iter().map(|c| c.text).collect()
}

/// Inclusive range sorted and clamped to `0..len`; `None` when nothing is left.
fn clamp(r: (usize, usize), len: usize) -> Option<(usize, usize)> {
    let (a, b) = if r.0 <= r.1 { r } else { (r.1, r.0) };
    (a < len).then(|| (a, b.min(len - 1)))
}

impl TableCache {
    pub fn with_converter(converter: Converter) -> Self {
        TableCache(Arc::new(State { converter: Some(converter), ..State::default() }))
    }

    #[doc(hidden)]
    pub fn sheet_entries(&self) -> usize {
        lock(&self.0.inner).sheets.len()
    }

    #[doc(hidden)]
    pub fn csv_entries(&self) -> usize {
        lock(&self.0.inner).csv.len()
    }

    /// Drops every cached version of `path` (all sheets), so its file handle is released
    /// once the viewer closes. Works for a file that is already gone.
    pub fn close(&self, path: &Path) {
        let canon = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut inner = lock(&self.0.inner);
        inner.csv.retain(|(k, _)| k.path != canon);
        inner.sheets.retain(|(k, _)| k.path != canon);
    }

    fn key(&self, path: &Path, sheet: usize, kind: Kind) -> Result<Key, String> {
        let canon = dunce::canonicalize(path).map_err(|e| format!("File tidak bisa dibuka: {e}"))?;
        let md = std::fs::metadata(&canon).map_err(|e| format!("File tidak bisa dibuka: {e}"))?;
        // a FIFO or device named x.csv would block File::open forever
        if !md.is_file() {
            return Err(NOT_A_TABLE.to_string());
        }
        if md.len() > MAX_TABLE_BYTES {
            return Err(TOO_LARGE.to_string());
        }
        let sheet = if matches!(kind, Kind::Sheet) { sheet } else { 0 };
        Ok(Key { path: canon, stamp: SourceStamp::of(&md), sheet })
    }

    fn entry(&self, path: &Path, sheet: usize) -> Result<Shared, String> {
        let kind = kind_of(path)?;
        let key = self.key(path, sheet, kind)?;
        if let Some(e) = lock(&self.0.inner).lookup(&key) {
            return Ok(e);
        }
        let gate = lock(&self.0.inner).building.entry(key.clone()).or_default().clone();
        let _building = lock(&gate);
        if let Some(e) = lock(&self.0.inner).lookup(&key) {
            return Ok(e);
        }
        let built = self.build(&key, kind);
        let mut inner = lock(&self.0.inner);
        inner.building.remove(&key);
        let e = Arc::new(Mutex::new(built?));
        inner.insert(key, matches!(kind, Kind::Sheet), e.clone());
        Ok(e)
    }

    fn build(&self, key: &Key, kind: Kind) -> Result<Entry, String> {
        match kind {
            Kind::Csv(delim) => {
                let src = CsvSource::open(&key.path, delim)?;
                let idx = src.index();
                let meta = TableMeta {
                    kind: "csv".into(),
                    sheets: Vec::new(),
                    sheet: 0,
                    rows: src.rows(),
                    cols: src.cols(),
                    delimiter: Some(char::from(idx.delimiter).to_string()),
                    encoding: Some(if idx.latin1 { "latin-1" } else { "utf-8" }.into()),
                    truncated: idx.truncated,
                };
                Ok(Entry { src: Box::new(src), meta, sort: None })
            }
            Kind::Sheet => {
                let _one = lock(&self.0.convert_gate);
                let owned;
                let conv = match &self.0.converter {
                    Some(c) => c,
                    None => {
                        owned = Converter::for_app()?;
                        &owned
                    }
                };
                // the sheet first: its child also writes the names, so they are a cache hit
                let src = conv.load_sheet(&key.path, key.sheet)?;
                let sheets = conv.sheet_names(&key.path)?;
                let meta = TableMeta {
                    kind: "sheet".into(),
                    sheets,
                    sheet: key.sheet,
                    rows: src.rows(),
                    cols: src.cols(),
                    delimiter: None,
                    encoding: None,
                    truncated: src.truncated(),
                };
                Ok(Entry { src: Box::new(src), meta, sort: None })
            }
        }
    }

    /// Parses (or reuses) the table. Spreadsheets run the sandboxed converter on a cache
    /// miss: blocking, up to its 30 s limit.
    pub fn open(&self, path: &Path, sheet: usize) -> Result<TableMeta, String> {
        let e = self.entry(path, sheet)?;
        Ok(lock(&e).meta.clone())
    }

    pub fn page(
        &self,
        path: &Path,
        view: &ViewReq,
        row_offset: usize,
        row_limit: usize,
        col_offset: usize,
        col_limit: usize,
    ) -> Result<Page, String> {
        if row_limit > MAX_ROW_LIMIT || col_limit > MAX_COL_LIMIT {
            return Err(PAGE_TOO_BIG.to_string());
        }
        let e = self.entry(path, view.sheet)?;
        let mut e = lock(&e);
        let row_end = row_offset.saturating_add(row_limit).min(e.display_rows(view.header));
        let col_end = col_offset.saturating_add(col_limit).min(e.src.cols());
        if row_offset >= row_end || col_offset >= col_end {
            return Ok(Page::default());
        }
        let order = e.order(view)?;
        let records = order.records(row_offset..row_end)?;
        let cols = col_offset..col_end;
        let read = e.src.read(&records, cols.clone())?;
        let header = if view.header {
            e.src.read(&[0], cols)?.pop().map(texts)
        } else {
            None
        };
        let kinds = read.iter().map(|r| r.iter().map(|c| c.kind).collect()).collect();
        let cells = read.into_iter().map(texts).collect();
        Ok(Page { rows: records, cells, kinds, header })
    }

    /// Full value and formula of record `row`, column `col`.
    pub fn cell(&self, path: &Path, sheet: usize, row: u32, col: usize) -> Result<CellDetail, String> {
        let e = self.entry(path, sheet)?;
        let mut e = lock(&e);
        e.src.check()?;
        let value = e.src.read(&[row], col..col.saturating_add(1))?.pop().and_then(|r| r.into_iter().next());
        // a missing or oversized formula sidecar only hides the formula
        let formula = e.src.formula(row, col).ok().flatten();
        Ok(CellDetail { value: value.map(|c| c.text).unwrap_or_default(), formula })
    }

    /// Case-insensitive search over the whole table; hits in display order, capped.
    pub fn search(&self, path: &Path, view: &ViewReq, query: &str) -> Result<SearchHits, String> {
        if query.len() > MAX_QUERY_BYTES {
            return Err(QUERY_TOO_LONG.to_string());
        }
        let e = self.entry(path, view.sheet)?;
        let mut e = lock(&e);
        let rows = e.src.rows();
        let first = u32::from(view.header);
        let inverse: Option<Vec<u32>> = match e.order(view)? {
            Order::Plain { .. } => None,
            Order::Perm(p) => {
                let mut inv = vec![u32::MAX; rows];
                for (d, &r) in p.iter().enumerate() {
                    if let Some(slot) = inv.get_mut(r as usize) {
                        *slot = d as u32;
                    }
                }
                Some(inv)
            }
        };
        let order = |r: u32| match &inverse {
            Some(inv) => inv.get(r as usize).copied().filter(|&d| d != u32::MAX),
            None => r.checked_sub(first),
        };
        ops::search(e.src.as_mut(), &order, query, SEARCH_CAP)
    }

    /// TSV of the inclusive display ranges (clamped to the table).
    pub fn copy(
        &self,
        path: &Path,
        view: &ViewReq,
        rows: (usize, usize),
        cols: (usize, usize),
    ) -> Result<String, String> {
        let e = self.entry(path, view.sheet)?;
        let mut e = lock(&e);
        let (Some(rows), Some(cols)) = (clamp(rows, e.display_rows(view.header)), clamp(cols, e.src.cols()))
        else {
            return Ok(String::new());
        };
        let width = cols.1 - cols.0 + 1;
        if (rows.1 - rows.0 + 1).saturating_mul(width) > MAX_COPY_CELLS {
            return Err(COPY_TOO_BIG.to_string());
        }
        let order = e.order(view)?;
        let mut out: Vec<Vec<String>> = Vec::with_capacity(rows.1 - rows.0 + 1);
        let mut bytes = 0usize;
        let mut start = rows.0;
        while start <= rows.1 {
            let end = (start + 1000).min(rows.1 + 1);
            let records = order.records(start..end)?;
            for row in e.src.read(&records, cols.0..cols.1 + 1)? {
                let row = texts(row);
                bytes += row.iter().map(|t| t.len() + 1).sum::<usize>();
                if bytes > MAX_COPY_BYTES {
                    return Err(COPY_TOO_BIG.to_string());
                }
                out.push(row);
            }
            start = end;
        }
        let tsv = ops::to_tsv(&out);
        if tsv.len() > MAX_COPY_BYTES {
            return Err(COPY_TOO_BIG.to_string());
        }
        Ok(tsv)
    }

    /// Original record indices of display rows `from..=to` (clamped).
    pub fn origin_rows(&self, path: &Path, view: &ViewReq, from: usize, to: usize) -> Result<Vec<u32>, String> {
        let e = self.entry(path, view.sheet)?;
        let mut e = lock(&e);
        let Some((a, b)) = clamp((from, to), e.display_rows(view.header)) else {
            return Ok(Vec::new());
        };
        if b - a + 1 > MAX_ORIGIN_ROWS {
            return Err(SELECTION_TOO_BIG.to_string());
        }
        let order = e.order(view)?;
        order.records(a..b + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::time::{Duration, SystemTime};

    const PLAIN: ViewReq = ViewReq { sheet: 0, header: false, sort: None };

    fn write(dir: &Path, name: &str, data: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        p
    }

    fn bump(p: &Path, secs: u64) {
        File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_secs(secs))
            .unwrap();
    }

    fn grid(rows: usize, cols: usize) -> String {
        let mut s = String::new();
        for r in 0..rows {
            let line: Vec<String> = (0..cols).map(|c| format!("R{r}C{c}")).collect();
            s.push_str(&line.join(","));
            s.push('\n');
        }
        s
    }

    #[test]
    fn page_windows_both_axes() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "g.csv", grid(10, 10).as_bytes());
        let c = TableCache::default();
        let m = c.open(&p, 0).unwrap();
        assert_eq!((m.kind.as_str(), m.rows, m.cols), ("csv", 10, 10));
        assert_eq!((m.delimiter.as_deref(), m.encoding.as_deref()), (Some(","), Some("utf-8")));
        let pg = c.page(&p, &PLAIN, 2, 3, 4, 2).unwrap();
        assert_eq!(pg.rows, [2, 3, 4]);
        assert_eq!(pg.cells, [["R2C4", "R2C5"], ["R3C4", "R3C5"], ["R4C4", "R4C5"]]);
        assert_eq!(pg.kinds, ["ss", "ss", "ss"]);
        assert_eq!(pg.header, None);
        // windows hanging over the edge are cut, past the end is empty
        let pg = c.page(&p, &PLAIN, 8, 5, 9, 5).unwrap();
        assert_eq!(pg.cells, [["R8C9"], ["R9C9"]]);
        assert_eq!(c.page(&p, &PLAIN, 10, 5, 0, 5).unwrap(), Page::default());
        assert_eq!(c.page(&p, &PLAIN, 0, 5, 10, 5).unwrap(), Page::default());
    }

    #[test]
    fn page_header_and_sort_map_rows() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "s.csv", b"name,n\nc,3\na,1\nb,2\n");
        let c = TableCache::default();
        let view = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 0, desc: false }) };
        let pg = c.page(&p, &view, 0, 10, 0, 2).unwrap();
        assert_eq!(pg.rows, [2, 3, 1]);
        assert_eq!(pg.cells[0], ["a", "1"]);
        assert_eq!(pg.kinds[0], "sn");
        assert_eq!(pg.header, Some(vec!["name".to_string(), "n".to_string()]));
        // header without sort: display row i = record i + 1
        let view = ViewReq { sort: None, ..view };
        assert_eq!(c.page(&p, &view, 1, 10, 1, 1).unwrap().rows, [2, 3]);
        let desc = ViewReq { sort: Some(SortReq { col: 1, desc: true }), ..view };
        assert_eq!(c.page(&p, &desc, 0, 10, 0, 1).unwrap().rows, [1, 3, 2]);
    }

    #[test]
    fn rejects_big_requests_and_files() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "g.csv", grid(3, 3).as_bytes());
        let c = TableCache::default();
        assert_eq!(c.page(&p, &PLAIN, 0, 501, 0, 10).unwrap_err(), PAGE_TOO_BIG);
        assert_eq!(c.page(&p, &PLAIN, 0, 10, 0, 201).unwrap_err(), PAGE_TOO_BIG);
        assert!(c.page(&p, &PLAIN, 0, 500, 0, 200).is_ok());
        let big = write(d.path(), "big.csv", b"");
        File::options().write(true).open(&big).unwrap().set_len(51 * 1024 * 1024).unwrap();
        assert_eq!(c.open(&big, 0).unwrap_err(), TOO_LARGE);
        let txt = write(d.path(), "a.txt", b"a,b\n");
        assert_eq!(c.open(&txt, 0).unwrap_err(), NOT_A_TABLE);
    }

    #[test]
    fn close_drops_every_entry_of_the_path() {
        let d = tempfile::tempdir().unwrap();
        let a = write(d.path(), "a.csv", b"1\n2\n");
        let b = write(d.path(), "b.csv", b"1\n");
        let c = TableCache::default();
        c.open(&a, 0).unwrap();
        c.open(&b, 0).unwrap();
        assert_eq!(c.csv_entries(), 2);
        c.close(&a);
        assert_eq!(c.csv_entries(), 1);
        std::fs::remove_file(&b).unwrap();
        c.close(&b); // already gone: matched by its plain path
        assert_eq!(c.csv_entries(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn non_regular_files_are_refused_without_opening() {
        let d = tempfile::tempdir().unwrap();
        let fifo = d.path().join("x.csv");
        let cpath = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) }, 0);
        // would block forever in File::open when not rejected
        assert_eq!(TableCache::default().open(&fifo, 0).unwrap_err(), NOT_A_TABLE);
    }

    #[test]
    fn tsv_extension_forces_tab() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "t.TSV", b"a,b\tc\n1,2\t3\n");
        let m = TableCache::default().open(&p, 0).unwrap();
        assert_eq!((m.cols, m.delimiter.as_deref()), (2, Some("\t")));
    }

    #[test]
    fn changed_file_reparses() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "c.csv", b"1\n2\n3\n");
        let c = TableCache::default();
        assert_eq!(c.open(&p, 0).unwrap().rows, 3);
        std::fs::write(&p, b"1\n2\n3\n4\n5\n").unwrap();
        bump(&p, 10);
        assert_eq!(c.open(&p, 0).unwrap().rows, 5);
        assert_eq!(c.csv_entries(), 1, "the old version is dropped");
        assert_eq!(c.page(&p, &PLAIN, 4, 5, 0, 1).unwrap().cells, [["5"]]);
        std::fs::write(&p, b"1\n2\n").unwrap();
        bump(&p, 20);
        assert_eq!(c.page(&p, &PLAIN, 4, 5, 0, 1).unwrap(), Page::default());
    }

    #[test]
    fn same_stamp_rewrite_never_panics() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "r.csv", b"h\n3\n1\n2\n");
        let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
        let c = TableCache::default();
        assert_eq!(c.open(&p, 0).unwrap().rows, 4);
        // same length, mtime put back (a coarse clock): the stamp cannot tell
        std::fs::write(&p, b"h\n3\n1\n\n\n").unwrap();
        File::options().write(true).open(&p).unwrap().set_modified(mtime).unwrap();
        let sorted = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 0, desc: false }) };
        assert_eq!(c.page(&p, &sorted, 0, 10, 0, 1).unwrap_err(), CHANGED);
        assert!(c.page(&p, &PLAIN, 0, 10, 0, 1).is_err());
        assert!(c.copy(&p, &PLAIN, (0, 3), (0, 0)).is_err());
        assert!(c.search(&p, &sorted, "1").is_err());
        assert!(c.origin_rows(&p, &sorted, 0, 2).is_err());
    }

    #[test]
    fn query_and_column_limits() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "q.csv", b"a,b\n");
        let c = TableCache::default();
        assert_eq!(c.search(&p, &PLAIN, &"x".repeat(1025)).unwrap_err(), QUERY_TOO_LONG);
        assert!(c.search(&p, &PLAIN, &"x".repeat(1024)).is_ok());
        assert_eq!(c.page(&p, &PLAIN, usize::MAX, 10, usize::MAX, 10).unwrap(), Page::default());
        assert_eq!(c.cell(&p, 0, 0, usize::MAX).unwrap().value, "");
        assert_eq!(c.copy(&p, &PLAIN, (0, usize::MAX), (usize::MAX, 0)).unwrap(), "a\tb");
        let sorted = ViewReq { sheet: 0, header: false, sort: Some(SortReq { col: usize::MAX, desc: true }) };
        assert_eq!(c.page(&p, &sorted, 0, 1, 0, 2).unwrap().rows, [0]);
    }

    #[test]
    fn csv_lru_keeps_four() {
        let d = tempfile::tempdir().unwrap();
        let c = TableCache::default();
        for i in 0..6 {
            let p = write(d.path(), &format!("{i}.csv"), b"a\n");
            c.open(&p, 0).unwrap();
        }
        assert_eq!(c.csv_entries(), CSV_ENTRIES);
    }

    #[test]
    fn search_order_and_cap() {
        let d = tempfile::tempdir().unwrap();
        let mut data = String::from("k,v\n");
        for i in 0..20_000 {
            data.push_str(&format!("m,{i}\n"));
        }
        let p = write(d.path(), "s.csv", data.as_bytes());
        let c = TableCache::default();
        let view = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 1, desc: true }) };
        let h = c.search(&p, &view, "M").unwrap();
        assert_eq!((h.total, h.hits.len(), h.capped), (20_000, SEARCH_CAP, true));
        assert_eq!(h.hits[0], (0, 0));
        assert_eq!(*h.hits.last().unwrap(), (SEARCH_CAP as u32 - 1, 0));
        // under sort, "19999" (record 20000) is display row 0
        let h = c.search(&p, &view, "19999").unwrap();
        assert_eq!((h.hits.as_slice(), h.capped), (&[(0, 1)][..], false));
        let h = c.search(&p, &ViewReq { sort: None, ..view }, "19999").unwrap();
        assert_eq!(h.hits, [(19_999, 1)]);
        let h = c.search(&p, &view, "1999").unwrap();
        assert!(h.hits.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(h.hits.len(), 12); // 1999, 11999, 19990..=19999
    }

    #[test]
    fn copy_with_sort_and_quotes() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "c.csv", b"h,x\n2,\"a\tb\"\n1,plain\n");
        let c = TableCache::default();
        let view = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 0, desc: false }) };
        assert_eq!(c.copy(&p, &view, (0, 1), (0, 1)).unwrap(), "1\tplain\n2\t\"a\tb\"");
        // reversed and over-long ranges are normalised and clamped
        assert_eq!(c.copy(&p, &view, (5, 1), (1, 9)).unwrap(), "\"a\tb\"");
        assert_eq!(c.copy(&p, &view, (7, 9), (0, 1)).unwrap(), "");
    }

    #[test]
    fn copy_refuses_huge_selection() {
        let d = tempfile::tempdir().unwrap();
        let row = vec!["1"; 1000].join(",") + "\n";
        let p = write(d.path(), "w.csv", row.repeat(1001).as_bytes());
        let c = TableCache::default();
        assert_eq!(c.copy(&p, &PLAIN, (0, 1000), (0, 999)).unwrap_err(), COPY_TOO_BIG);
        assert_eq!(c.copy(&p, &PLAIN, (0, 999), (0, 999)).unwrap().len(), 1000 * 2000 - 1);
        // byte cap: 300 cells of 30 000 bytes
        let fat = format!("{}\n", "x".repeat(30_000)).repeat(300);
        let p = write(d.path(), "fat.csv", fat.as_bytes());
        assert_eq!(c.copy(&p, &PLAIN, (0, 299), (0, 0)).unwrap_err(), COPY_TOO_BIG);
    }

    #[test]
    fn origin_rows_follow_the_view() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "o.csv", b"h\n3\n1\n2\n");
        let c = TableCache::default();
        let view = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 0, desc: false }) };
        assert_eq!(c.origin_rows(&p, &view, 0, 2).unwrap(), [2, 3, 1]);
        assert_eq!(c.origin_rows(&p, &ViewReq { sort: None, ..view }, 2, 0).unwrap(), [1, 2, 3]);
        let big = write(d.path(), "big.csv", "1\n".repeat(100_002).as_bytes());
        assert_eq!(c.origin_rows(&big, &PLAIN, 0, 100_000).unwrap_err(), SELECTION_TOO_BIG);
        assert_eq!(c.origin_rows(&big, &PLAIN, 0, 99_999).unwrap().len(), 100_000);
    }

    #[test]
    fn cell_detail_for_csv() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "c.csv", b"a,b\nc,d\n");
        let c = TableCache::default();
        let cd = c.cell(&p, 0, 1, 1).unwrap();
        assert_eq!(cd, CellDetail { value: "d".into(), formula: None });
        assert_eq!(c.cell(&p, 0, 0, 7).unwrap().value, "");
        assert!(c.cell(&p, 0, 9, 0).is_err());
    }

    #[test]
    fn sort_permutation_is_reused() {
        let d = tempfile::tempdir().unwrap();
        let p = write(d.path(), "r.csv", b"3\n1\n2\n");
        let c = TableCache::default();
        let view = ViewReq { sheet: 0, header: false, sort: Some(SortReq { col: 0, desc: false }) };
        c.page(&p, &view, 0, 3, 0, 1).unwrap();
        let e = c.entry(&p, 0).unwrap();
        let first = lock(&e).sort.as_ref().map(|(_, perm)| Arc::as_ptr(perm)).unwrap();
        c.page(&p, &view, 1, 2, 0, 1).unwrap();
        let again = lock(&e).sort.as_ref().map(|(_, perm)| Arc::as_ptr(perm)).unwrap();
        assert_eq!(first, again);
    }

    /// Release-mode timings: `cargo test --release --lib fs::table::cache::tests::perf_million_rows -- --ignored --nocapture`.
    /// The xlsx part needs the app binary (`table-convert` child): `HERDR_PERF_EXE`, default `target/debug/adinverse-studio`.
    #[test]
    #[ignore]
    fn perf_million_rows() {
        use std::io::Write;
        use std::time::Instant;

        fn median(mut v: Vec<Duration>) -> Duration {
            v.sort();
            v[v.len() / 2]
        }
        // xorshift, no extra dependency
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };

        let d = tempfile::tempdir().unwrap();
        let csv = d.path().join("big.csv");
        {
            let mut w = std::io::BufWriter::new(File::create(&csv).unwrap());
            for r in 0..1_000_000u32 {
                writeln!(w, "{r},name{},{},2024-01-{:02},x{},y{},z{},w{}", r % 977, r % 13, r % 28 + 1, r % 7, r % 11, r % 5, r % 3).unwrap();
            }
        }
        let c = TableCache::default();
        let t = Instant::now();
        let m = c.open(&csv, 0).unwrap();
        let open_csv = t.elapsed();
        assert_eq!((m.rows, m.cols), (1_000_000, 8));
        let mut pages = Vec::new();
        for _ in 0..20 {
            let r = rnd(999_000) as usize;
            let t = Instant::now();
            let pg = c.page(&csv, &PLAIN, r, 200, 0, 50).unwrap();
            pages.push(t.elapsed());
            assert_eq!(pg.rows.len(), 200);
        }
        let page_med = median(pages);
        let view = ViewReq { sheet: 0, header: false, sort: Some(SortReq { col: 1, desc: false }) };
        let t = Instant::now();
        c.page(&csv, &view, 0, 200, 0, 50).unwrap();
        let sort_first = t.elapsed();
        let mut sorted = Vec::new();
        for _ in 0..20 {
            let r = rnd(999_000) as usize;
            let t = Instant::now();
            c.page(&csv, &view, r, 200, 0, 50).unwrap();
            sorted.push(t.elapsed());
        }
        let sorted_med = median(sorted);

        let exe = std::env::var_os("HERDR_PERF_EXE")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/adinverse-studio"));
        let (mut open_x, mut page_x) = (None, None);
        if exe.exists() {
            let xl = d.path().join("wide.xlsx");
            let mut wb = rust_xlsxwriter::Workbook::new();
            let ws = wb.add_worksheet();
            for r in 0..2_000u32 {
                for col in 0..200u16 {
                    ws.write_number(r, col, f64::from(r * 7 + u32::from(col))).unwrap();
                }
            }
            wb.save(&xl).unwrap();
            let conv = Converter {
                exe,
                cache_root: d.path().join("tables"),
                limits: super::super::sandbox::Limits::default(),
                cache_cap: super::super::sandbox::CACHE_CAP,
            };
            let xc = TableCache::with_converter(conv);
            let t = Instant::now();
            xc.open(&xl, 0).unwrap();
            open_x = Some(t.elapsed());
            let mut v = Vec::new();
            for _ in 0..20 {
                let r = rnd(1_800) as usize;
                let cc = rnd(150) as usize;
                let t = Instant::now();
                xc.page(&xl, &PLAIN, r, 200, cc, 50).unwrap();
                v.push(t.elapsed());
            }
            page_x = Some(median(v));
        }

        println!("csv 1000000x8: open {open_csv:?}");
        println!("csv page 200x50 (median of 20): {page_med:?}");
        println!("csv sort first page: {sort_first:?}; sorted page median: {sorted_med:?}");
        println!("xlsx 2000x200: open {open_x:?}, page median {page_x:?}");
        assert!(open_csv < Duration::from_secs(3));
        assert!(page_med < Duration::from_millis(50));
        assert!(sorted_med < Duration::from_millis(50));
        if let (Some(o), Some(p)) = (open_x, page_x) {
            assert!(o < Duration::from_secs(3));
            assert!(p < Duration::from_millis(50));
        }
    }
}
