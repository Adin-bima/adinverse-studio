//! Spreadsheet to CSV conversion. Runs only inside the sandboxed `table-convert` child
//! (see `sandbox.rs`): calamine may allocate without bound on a hostile file, so the
//! process memory/CPU limits are the real protection. The checks here are cheap first lines.
//!
//! Output in `--out <dir>` (each file written to a temp name, then renamed):
//! - `source.json`: length and mtime of the file as read (from the open handle)
//! - `names.json`: sheet names
//! - `<i>.csv`: sheet `i` as RFC 4180 UTF-8, absolute A1 grid (row 0 / col 0 kept)
//! - `<i>.json`: [`SheetMeta`], written after the CSV is complete
//! - `<i>.formulas.json`: [`Formulas`], written last (absent when the child died there)

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use calamine::{open_workbook_auto_from_rs, open_workbook_from_rs, Data, Reader, Sheets};
use serde::{Deserialize, Serialize};

use super::csv_src::MAX_CELL_BYTES;
use super::source::Cell;
use super::{MAX_SHEET_CELLS, MAX_SHEET_CSV_BYTES, MAX_TABLE_BYTES, SHEET_TOO_BIG, TOO_LARGE};

/// Real (inflated) bytes allowed in a zip based workbook, all entries together.
const MAX_UNZIPPED_BYTES: u64 = 512 * 1024 * 1024;
/// Real inflated bytes allowed for a single entry.
const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SHEETS: usize = 10_000;
const MAX_FORMULA_BYTES: usize = 8 * 1024;
pub const MAX_FORMULAS: usize = 500_000;
/// Size cap of `<i>.formulas.json` (the parent refuses larger files).
pub const MAX_FORMULAS_JSON: u64 = 10 * 1024 * 1024;
/// JSON bytes of the formula entries written; leaves room for the wrapper object.
const MAX_FORMULAS_TOTAL: usize = MAX_FORMULAS_JSON as usize - 1024;
const CORRUPT: &str = "File spreadsheet rusak";
pub const CHANGED: &str = "File berubah saat dibaca, coba lagi";
pub const NOT_FOUND: &str = "Sheet tidak ditemukan";

pub const SOURCE_FILE: &str = "source.json";
pub const NAMES_FILE: &str = "names.json";

pub fn csv_file(i: usize) -> String {
    format!("{i}.csv")
}
pub fn meta_file(i: usize) -> String {
    format!("{i}.json")
}
pub fn formulas_file(i: usize) -> String {
    format!("{i}.formulas.json")
}

/// Identity of the input as read: length and mtime (ns since the epoch, 0 if earlier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceStamp {
    pub len: u64,
    pub mtime_ns: u64,
}

impl SourceStamp {
    pub fn of(md: &std::fs::Metadata) -> Self {
        let mtime_ns = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
        SourceStamp { len: md.len(), mtime_ns }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetMeta {
    pub name: String,
    /// Rows and columns of the sheet in the workbook (A1 based).
    pub rows: u32,
    pub cols: u32,
    /// The CSV holds fewer cells than the sheet (cell or byte cap).
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formulas {
    /// (row, col, text starting with `=`), absolute positions.
    pub cells: Vec<(u32, u32, String)>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetSel {
    Names,
    Index(usize),
}

impl std::str::FromStr for SheetSel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        if s == "names" {
            return Ok(SheetSel::Names);
        }
        s.parse().map(SheetSel::Index).map_err(|_| format!("--sheet harus angka atau names: {s}"))
    }
}

impl std::fmt::Display for SheetSel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SheetSel::Names => f.write_str("names"),
            SheetSel::Index(i) => write!(f, "{i}"),
        }
    }
}

fn read_err(e: impl std::fmt::Display) -> String {
    format!("File spreadsheet tidak bisa dibaca: {e}")
}

/// Reads the input once (no second open later, so nothing can be swapped in between).
fn read_input(path: &Path) -> Result<(Vec<u8>, SourceStamp), String> {
    let f = File::open(path).map_err(|e| format!("File tidak bisa dibuka: {e}"))?;
    let md = f.metadata().map_err(|e| e.to_string())?;
    if !md.is_file() {
        return Err("Bukan file biasa".to_string());
    }
    if md.len() > MAX_TABLE_BYTES {
        return Err(TOO_LARGE.to_string());
    }
    let mut bytes = Vec::with_capacity(md.len() as usize);
    f.take(MAX_TABLE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 != md.len() {
        return Err(CHANGED.to_string());
    }
    Ok((bytes, SourceStamp::of(&md)))
}

/// legacy .xls is an OLE container; everything else must be a well formed zip whose real
/// inflated size fits the budget.
fn check_bytes(bytes: &[u8]) -> Result<(), String> {
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Ok(());
    }
    guard_zip(Cursor::new(bytes), MAX_UNZIPPED_BYTES, MAX_ENTRY_BYTES)
}

/// `eocd + 22 + comment_len == len`: refuses zips with trailing bytes or a second
/// end-of-central-directory record hidden in the comment.
fn eocd_ok<R: Read + Seek>(r: &mut R) -> Result<(), String> {
    let len = r.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let tail = len.min(22 + 65_535);
    r.seek(SeekFrom::Start(len - tail)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; tail as usize];
    r.read_exact(&mut buf).map_err(|e| e.to_string())?;
    let eocd = buf.windows(4).rposition(|w| w == [0x50, 0x4b, 0x05, 0x06]).ok_or(CORRUPT)?;
    if buf.len() < eocd + 22 {
        return Err(CORRUPT.to_string());
    }
    let comment = u16::from_le_bytes([buf[eocd + 20], buf[eocd + 21]]) as usize;
    if eocd + 22 + comment != buf.len() {
        return Err(CORRUPT.to_string());
    }
    r.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    Ok(())
}

/// Inflate every entry into a sink, enforcing the budget on REAL bytes (declared sizes
/// are attacker controlled) and requiring real size == declared size. Nothing is stored.
fn guard_zip<R: Read + Seek>(mut file: R, max_total: u64, max_entry: u64) -> Result<(), String> {
    eocd_ok(&mut file)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| CORRUPT.to_string())?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|_| CORRUPT.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let declared = entry.size();
        if declared > max_entry {
            return Err(SHEET_TOO_BIG.to_string());
        }
        let allowed = max_entry.min(max_total - total);
        let real = io::copy(&mut (&mut entry).take(allowed + 1), &mut io::sink())
            .map_err(|_| CORRUPT.to_string())?;
        if real > allowed {
            return Err(SHEET_TOO_BIG.to_string());
        }
        if real != declared {
            return Err(CORRUPT.to_string());
        }
        total += real;
    }
    Ok(())
}

type Book<'a> = Sheets<Cursor<&'a [u8]>>;

fn open_book<'a>(bytes: &'a [u8], ext: &str) -> Result<Book<'a>, String> {
    let c = Cursor::new(bytes);
    Ok(match ext {
        "xls" | "xla" => Sheets::Xls(open_workbook_from_rs(c).map_err(read_err)?),
        "xlsx" | "xlsm" | "xlam" => Sheets::Xlsx(open_workbook_from_rs(c).map_err(read_err)?),
        "xlsb" => Sheets::Xlsb(open_workbook_from_rs(c).map_err(read_err)?),
        "ods" => Sheets::Ods(open_workbook_from_rs(c).map_err(read_err)?),
        _ => open_workbook_auto_from_rs(c).map_err(read_err)?,
    })
}

/// Writes `name` through a temp file and a rename; on any error the temp file is removed.
fn write_atomic(out: &Path, name: &str, fill: impl FnOnce(&mut BufWriter<File>) -> Result<(), String>) -> Result<(), String> {
    let tmp = out.join(format!("{name}.tmp-{}", std::process::id()));
    let r = (|| {
        let mut w = BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
        fill(&mut w)?;
        w.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, out.join(name)).map_err(|e| e.to_string())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn write_json<T: Serialize>(out: &Path, name: &str, v: &T) -> Result<(), String> {
    write_atomic(out, name, |w| serde_json::to_writer(w, v).map_err(|e| e.to_string()))
}

/// Child entry: convert `input` into `out`. `Err` = message for the user.
pub fn run(input: &Path, sel: SheetSel, out: &Path) -> Result<(), String> {
    let (bytes, stamp) = read_input(input)?;
    write_json(out, SOURCE_FILE, &stamp)?;
    check_bytes(&bytes)?;
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mut wb = open_book(&bytes, &ext)?;
    let mut names = wb.sheet_names();
    names.truncate(MAX_SHEETS);
    write_json(out, NAMES_FILE, &names)?;
    let SheetSel::Index(i) = sel else { return Ok(()) };
    let name = names.get(i).ok_or(NOT_FOUND)?.clone();

    let range = wb.worksheet_range(&name).map_err(read_err)?;
    let (rows, cols) = range.end().map_or((0, 0), |(r, c)| (r + 1, c + 1));
    let mut truncated = false;
    write_atomic(out, &csv_file(i), |w| {
        truncated = write_csv(w, rows, cols, MAX_SHEET_CELLS, MAX_SHEET_CSV_BYTES, |r, c| {
            range.get_value((r, c)).map_or(Cow::Borrowed(""), |d| Cow::Owned(cell_of(d).text))
        })
        .map_err(|e| e.to_string())?;
        Ok(())
    })?;
    drop(range);
    write_json(out, &meta_file(i), &SheetMeta { name: name.clone(), rows, cols, truncated })?;

    let formulas = read_formulas(&mut wb, &name)?;
    write_json(out, &formulas_file(i), &formulas)
}

fn read_formulas(wb: &mut Book<'_>, name: &str) -> Result<Formulas, String> {
    let mut f = Formulas::default();
    let mut total = 0usize;
    let mut push = |f: &mut Formulas, r: u32, c: u32, t: &str| -> bool {
        let t = t.trim();
        if t.is_empty() {
            return true;
        }
        if f.cells.len() >= MAX_FORMULAS || total >= MAX_FORMULAS_TOTAL {
            f.truncated = true;
            return false;
        }
        let mut text = if t.starts_with('=') { String::new() } else { "=".to_string() };
        text.push_str(cap_str(t, MAX_FORMULA_BYTES));
        if text.len() < t.len() {
            text.push('\u{2026}');
        }
        // exact JSON size of `[r,c,"text"],`
        let entry = serde_json::to_string(&(r, c, &text)).map_or(usize::MAX, |j| j.len() + 1);
        if total.saturating_add(entry) > MAX_FORMULAS_TOTAL {
            f.truncated = true;
            return false;
        }
        total += entry;
        f.cells.push((r, c, text));
        true
    };
    if let Sheets::Xlsx(x) = wb {
        // streamed: a sparse sheet with formulas in far corners never becomes a dense grid
        let mut rdr = x.worksheet_cells_reader(name).map_err(read_err)?;
        while let Some(cell) = rdr.next_formula().map_err(read_err)? {
            let (r, c) = cell.get_position();
            if !push(&mut f, r, c, cell.get_value()) {
                break;
            }
        }
        return Ok(f);
    }
    let range = wb.worksheet_formula(name).map_err(read_err)?;
    let (r0, c0) = range.start().unwrap_or((0, 0));
    for (r, c, t) in range.used_cells() {
        if !push(&mut f, r0 + r as u32, c0 + c as u32, t) {
            break;
        }
    }
    Ok(f)
}

/// Longest prefix of `s` that is at most `max` bytes and ends on a char boundary.
fn cap_str(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut cut = max;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    &s[..cut]
}

/// RFC 4180 field: quoted when it holds a delimiter, quote or line break.
fn field_len(s: &str) -> usize {
    if s.bytes().any(|b| matches!(b, b',' | b'"' | b'\r' | b'\n')) {
        s.len() + 2 + s.bytes().filter(|&b| b == b'"').count()
    } else {
        s.len()
    }
}

fn write_field<W: Write>(w: &mut W, s: &str) -> io::Result<()> {
    if s.bytes().any(|b| matches!(b, b',' | b'"' | b'\r' | b'\n')) {
        w.write_all(b"\"")?;
        w.write_all(s.replace('"', "\"\"").as_bytes())?;
        w.write_all(b"\"")
    } else {
        w.write_all(s.as_bytes())
    }
}

/// Writes a `rows` x `cols` grid as CSV, stopping before the cell or byte cap (whole rows
/// only). Rows are padded to full width so row and column numbers stay A1 true; a single
/// empty column is written as `""` because a blank line is not a CSV record. Returns
/// whether the output is cut short.
pub fn write_csv<'a, W: Write>(
    w: &mut W,
    rows: u32,
    cols: u32,
    max_cells: u64,
    max_bytes: u64,
    cell: impl Fn(u32, u32) -> Cow<'a, str>,
) -> io::Result<bool> {
    if rows == 0 || cols == 0 {
        return Ok(false);
    }
    let cols_out = u64::from(cols).min(max_cells.max(1)) as u32;
    let rows_out = u64::from(rows).min((max_cells / u64::from(cols_out)).max(1)) as u32;
    let mut truncated = cols_out < cols || rows_out < rows;
    let mut written = 0u64;
    for r in 0..rows_out {
        // first pass: exact encoded length, so the byte cap never cuts a row
        let mut len = 2 + u64::from(cols_out - 1);
        for c in 0..cols_out {
            len += field_len(&cell(r, c)) as u64;
        }
        if cols_out == 1 && len == 2 {
            len += 2;
        }
        if written + len > max_bytes {
            truncated = true;
            break;
        }
        for c in 0..cols_out {
            if c > 0 {
                w.write_all(b",")?;
            }
            let v = cell(r, c);
            if cols_out == 1 && v.is_empty() {
                w.write_all(b"\"\"")?;
            } else {
                write_field(w, &v)?;
            }
        }
        w.write_all(b"\r\n")?;
        written += len;
    }
    Ok(truncated)
}

fn capped(text: &str, kind: char) -> Cell {
    if text.len() <= MAX_CELL_BYTES {
        return Cell { text: text.to_owned(), kind, truncated: false };
    }
    let mut text = cap_str(text, MAX_CELL_BYTES).to_owned();
    text.push('\u{2026}');
    Cell { text, kind: 's', truncated: true }
}

fn iso(dt: chrono::NaiveDateTime) -> String {
    if dt.time() == chrono::NaiveTime::MIN {
        dt.format("%Y-%m-%d").to_string()
    } else {
        dt.format("%Y-%m-%d %H:%M:%S").to_string()
    }
}

/// Display text of one calamine value (copies at most `MAX_CELL_BYTES` of a string).
pub fn cell_of(d: &Data) -> Cell {
    match d {
        Data::Empty => Cell::empty(),
        Data::String(s) if s.is_empty() => Cell::empty(),
        Data::String(s) => capped(s, 's'),
        Data::Float(f) => capped(&f.to_string(), 'n'),
        Data::Int(i) => capped(&i.to_string(), 'n'),
        Data::Bool(b) => capped(if *b { "TRUE" } else { "FALSE" }, 'b'),
        Data::Error(e) => capped(&e.to_string(), 'e'),
        Data::DateTime(dt) if dt.is_duration() => match dt.as_duration() {
            Some(d) => {
                let s = d.num_seconds();
                let (sign, s) = if s < 0 { ("-", -s) } else { ("", s) };
                capped(&format!("{sign}{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), 'd')
            }
            None => capped(&dt.as_f64().to_string(), 'n'),
        },
        Data::DateTime(dt) => match dt.as_datetime() {
            Some(t) => capped(&iso(t), 'd'),
            None => capped(&dt.as_f64().to_string(), 'n'),
        },
        Data::DateTimeIso(s) | Data::DurationIso(s) => capped(s, 'd'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::CellErrorType;

    fn csv(rows: u32, cols: u32, cells: u64, bytes: u64, f: impl Fn(u32, u32) -> String) -> (String, bool) {
        let mut out = Vec::new();
        let t = write_csv(&mut out, rows, cols, cells, bytes, |r, c| Cow::Owned(f(r, c))).unwrap();
        (String::from_utf8(out).unwrap(), t)
    }

    #[test]
    fn csv_quotes_and_pads() {
        let (s, t) = csv(2, 3, 100, 1 << 20, |r, c| match (r, c) {
            (0, 0) => "a,b".into(),
            (0, 1) => "say \"hi\"".into(),
            (1, 2) => "two\nlines".into(),
            _ => String::new(),
        });
        assert_eq!(s, "\"a,b\",\"say \"\"hi\"\"\",\r\n,,\"two\nlines\"\r\n");
        assert!(!t);
    }

    #[test]
    fn csv_single_empty_column_is_a_record() {
        let (s, _) = csv(3, 1, 100, 1 << 20, |r, _| if r == 1 { "x".into() } else { String::new() });
        assert_eq!(s, "\"\"\r\nx\r\n\"\"\r\n");
    }

    #[test]
    fn csv_cell_cap_keeps_whole_rows() {
        let (s, t) = csv(10, 3, 7, 1 << 20, |_, _| "v".into());
        assert_eq!(s.lines().count(), 2);
        assert!(t);
        // wider than the cap: one row, cut columns
        let (s, t) = csv(2, 10, 4, 1 << 20, |_, _| "v".into());
        assert_eq!(s, "v,v,v,v\r\n");
        assert!(t);
    }

    #[test]
    fn csv_byte_cap_stops_before_the_row() {
        // each row "abc,abc\r\n" = 9 bytes
        let (s, t) = csv(5, 2, 100, 20, |_, _| "abc".into());
        assert_eq!(s.len(), 18);
        assert!(t);
        let (s, t) = csv(2, 2, 100, 18, |_, _| "abc".into());
        assert_eq!(s.len(), 18);
        assert!(!t);
    }

    #[test]
    fn csv_empty_sheet_writes_nothing() {
        assert_eq!(csv(0, 0, 10, 10, |_, _| String::new()), (String::new(), false));
    }

    #[test]
    fn sheet_sel_parses() {
        assert_eq!("names".parse::<SheetSel>().unwrap(), SheetSel::Names);
        assert_eq!("3".parse::<SheetSel>().unwrap(), SheetSel::Index(3));
        assert!("x".parse::<SheetSel>().is_err());
        assert_eq!(SheetSel::Index(2).to_string(), "2");
    }

    #[test]
    fn cell_text_rules() {
        let e = cell_of(&Data::Error(CellErrorType::Div0));
        assert_eq!((e.text.as_str(), e.kind), ("#DIV/0!", 'e'));
        let b = cell_of(&Data::Bool(true));
        assert_eq!((b.text.as_str(), b.kind), ("TRUE", 'b'));
        assert_eq!(cell_of(&Data::Float(1.0)).text, "1");
        assert_eq!(cell_of(&Data::Float(1.5)).text, "1.5");
        assert_eq!(cell_of(&Data::Empty).kind, ' ');
        assert_eq!(cell_of(&Data::DateTimeIso("2026-11-27".into())).kind, 'd');
        let d = calamine::ExcelDateTime::new(-0.5, calamine::ExcelDateTimeType::TimeDelta, false);
        assert_eq!(cell_of(&Data::DateTime(d)).text, "-12:00:00");
        let c = cell_of(&Data::String("é".repeat(MAX_CELL_BYTES)));
        assert!(c.truncated && c.text.len() <= MAX_CELL_BYTES + 3 && c.text.ends_with('\u{2026}'));
    }

    fn make_zip(entries: &[(&str, &[u8])], comment: Option<&str>) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            w.start_file(*name, opt).unwrap();
            w.write_all(data).unwrap();
        }
        if let Some(c) = comment {
            w.set_comment(c).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// Overwrite the declared uncompressed size in local and central headers.
    fn lie_about_size(z: &mut [u8], size: u32) {
        let sig = |s: [u8; 4]| z.windows(4).position(|w| w == s).unwrap();
        let (l, c) = (sig([0x50, 0x4b, 0x03, 0x04]), sig([0x50, 0x4b, 0x01, 0x02]));
        z[l + 22..l + 26].copy_from_slice(&size.to_le_bytes());
        z[c + 24..c + 28].copy_from_slice(&size.to_le_bytes());
    }

    #[test]
    fn zip_budget_counts_real_bytes() {
        let zeros = vec![0u8; 2 * 1024 * 1024];
        let honest = make_zip(&[("a.xml", &zeros)], None);
        assert!(guard_zip(Cursor::new(honest.clone()), 4 << 20, 4 << 20).is_ok());
        let e = guard_zip(Cursor::new(honest.clone()), 4 << 20, 1 << 20).unwrap_err();
        assert_eq!(e, SHEET_TOO_BIG);
        let two = make_zip(&[("a", &zeros), ("b", &zeros)], None);
        assert_eq!(guard_zip(Cursor::new(two), 3 << 20, 4 << 20).unwrap_err(), SHEET_TOO_BIG);
        // declares 1 KB, inflates to 2 MiB: never trusted
        let mut liar = honest;
        lie_about_size(&mut liar, 1024);
        assert!(guard_zip(Cursor::new(liar), 4 << 20, 1 << 20).is_err());
    }

    #[test]
    fn eocd_must_end_the_file() {
        let ok = make_zip(&[("a", b"x")], Some("hello"));
        assert!(guard_zip(Cursor::new(ok.clone()), 1 << 20, 1 << 20).is_ok());
        let mut trailing = ok;
        trailing.extend_from_slice(b"junk");
        assert_eq!(guard_zip(Cursor::new(trailing), 1 << 20, 1 << 20).unwrap_err(), CORRUPT);
        assert!(check_bytes(b"not a zip at all").is_err());
    }

    #[test]
    fn write_atomic_removes_its_temp_file_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let e = write_atomic(dir.path(), "x.csv", |w| {
            w.write_all(b"partial").map_err(|e| e.to_string())?;
            Err("boom".to_string())
        });
        assert_eq!(e.unwrap_err(), "boom");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        write_atomic(dir.path(), "y.csv", |w| w.write_all(b"ok").map_err(|e| e.to_string())).unwrap();
        assert_eq!(std::fs::read(dir.path().join("y.csv")).unwrap(), b"ok");
    }

    #[test]
    fn oversize_input_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.xlsx");
        File::create(&p).unwrap().set_len(MAX_TABLE_BYTES + 1).unwrap();
        assert_eq!(run(&p, SheetSel::Names, dir.path()).unwrap_err(), TOO_LARGE);
    }

    #[test]
    fn unreadable_ole_gets_indonesian_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.xls");
        std::fs::write(&p, [0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3, 4]).unwrap();
        let e = run(&p, SheetSel::Names, dir.path()).unwrap_err();
        assert!(e.starts_with("File spreadsheet tidak bisa dibaca: "), "{e}");
    }
}
