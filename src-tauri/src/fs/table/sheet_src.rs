//! Spreadsheet source: the workbook is parsed in the sandboxed child (`sandbox.rs`), which
//! writes the sheet as CSV; this side only pages through that CSV with `CsvSource`.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::de::{Deserializer, IgnoredAny, SeqAccess, Visitor};
use serde::Deserialize;

use super::convert::{self, SheetMeta, MAX_FORMULAS};
use super::csv_src::CsvSource;
use super::sandbox::{clean_sheet_name, read_json, Converter, LiveDir};
use super::source::{Cell, Source};
use super::{MAX_SHEET_CSV_BYTES, TRUNCATED_NOTE};

const MAX_META_JSON: u64 = 64 * 1024;
/// The converter keeps the JSON it writes under this size (`convert::MAX_FORMULAS_JSON`).
const MAX_FORMULAS_JSON: u64 = convert::MAX_FORMULAS_JSON;
const NO_FORMULAS: &str = "Rumus tidak tersedia: sheet terlalu besar atau rusak";

/// Sheet names of `path`, parsed in the sandbox (cached).
pub fn sheet_names(path: &Path) -> Result<Vec<String>, String> {
    Converter::for_app()?.sheet_names(path)
}

/// Sheet `index` of `path`, parsed in the sandbox (cached). Blocking: call it from
/// `spawn_blocking`, the child may take up to its wall-clock limit.
pub fn load_sheet(path: &Path, index: usize) -> Result<SheetSource, String> {
    Converter::for_app()?.load_sheet(path, index)
}

pub struct SheetSource {
    csv: CsvSource,
    meta: SheetMeta,
    formulas_path: PathBuf,
    formulas: Option<HashMap<(u32, u32), String>>,
    /// Keeps the cache directory out of `prune` while this source lives.
    _live: LiveDir,
}

/// `Formulas` read straight into a map, keeping at most `MAX_FORMULAS` entries (the rest of
/// the list is parsed and dropped), so a crafted sidecar never builds a larger map.
#[derive(Deserialize)]
struct FormulaMap {
    #[serde(deserialize_with = "capped_map")]
    cells: HashMap<(u32, u32), String>,
}

fn capped_map<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<(u32, u32), String>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = HashMap<(u32, u32), String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list of [row, col, formula]")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut m = HashMap::new();
            while m.len() < MAX_FORMULAS {
                match seq.next_element::<(u32, u32, String)>()? {
                    Some((r, c, t)) => m.insert((r, c), t),
                    None => return Ok(m),
                };
            }
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(m)
        }
    }
    d.deserialize_seq(V)
}

impl SheetSource {
    /// Opens the converted sheet `index` in cache directory `dir`.
    pub fn open_dir(dir: &Path, index: usize) -> Result<Self, String> {
        let meta: SheetMeta = read_json(&dir.join(convert::meta_file(index)), MAX_META_JSON)?;
        let csv = CsvSource::open_limited(&dir.join(convert::csv_file(index)), b',', MAX_SHEET_CSV_BYTES)?;
        Ok(SheetSource {
            csv,
            meta: SheetMeta { name: clean_sheet_name(&meta.name), ..meta },
            formulas_path: dir.join(convert::formulas_file(index)),
            formulas: None,
            _live: LiveDir::new(dir),
        })
    }

    /// Cleaned for display (`clean_sheet_name`).
    pub fn name(&self) -> &str {
        &self.meta.name
    }

    /// The CSV holds only the first part of the sheet.
    pub fn truncated(&self) -> bool {
        self.meta.truncated
    }

    pub fn note(&self) -> Option<&'static str> {
        self.meta.truncated.then_some(TRUNCATED_NOTE)
    }
}

/// The CSV has no types: restore the kinds the converter writes recognisably.
fn refine(c: &mut Cell) {
    if c.kind != 's' || c.truncated {
        return;
    }
    let t = c.text.as_str();
    c.kind = if t == "TRUE" || t == "FALSE" {
        'b'
    } else if is_error(t) {
        'e'
    } else if is_date(t) || is_duration(t) {
        'd'
    } else {
        's'
    };
}

fn is_error(t: &str) -> bool {
    matches!(
        t,
        "#DIV/0!" | "#N/A" | "#NAME?" | "#NULL!" | "#NUM!" | "#REF!" | "#VALUE!" | "#GETTING_DATA"
    )
}

fn digits(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_digit())
}

/// `YYYY-MM-DD`, optionally followed by ` ` or `T` and `HH:MM:SS` (plus fraction).
fn is_date(t: &str) -> bool {
    let (d, time) = match t.find([' ', 'T']) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    let mut p = d.split('-');
    let date_ok = matches!((p.next(), p.next(), p.next(), p.next()),
        (Some(y), Some(m), Some(dd), None) if digits(y, 4) && digits(m, 2) && digits(dd, 2));
    date_ok && time.is_none_or(|t| is_clock(t.split('.').next().unwrap_or("")))
}

fn is_clock(t: &str) -> bool {
    let mut p = t.split(':');
    matches!((p.next(), p.next(), p.next(), p.next()),
        (Some(h), Some(m), Some(s), None) if digits(h, 2) && digits(m, 2) && digits(s, 2))
}

/// `[-]H:MM:SS` as written for durations.
fn is_duration(t: &str) -> bool {
    let t = t.strip_prefix('-').unwrap_or(t);
    let mut p = t.split(':');
    matches!((p.next(), p.next(), p.next(), p.next()),
        (Some(h), Some(m), Some(s), None)
            if !h.is_empty() && h.bytes().all(|b| b.is_ascii_digit()) && digits(m, 2) && digits(s, 2))
}

impl Source for SheetSource {
    fn rows(&self) -> usize {
        self.csv.rows()
    }

    fn cols(&self) -> usize {
        self.csv.cols()
    }

    fn read(&mut self, rows: &[u32], cols: Range<usize>) -> Result<Vec<Vec<Cell>>, String> {
        let mut out = self.csv.read(rows, cols)?;
        out.iter_mut().flatten().for_each(refine);
        Ok(out)
    }

    fn scan(
        &mut self,
        cols: Range<usize>,
        f: &mut dyn FnMut(u32, &[Cell]) -> bool,
    ) -> Result<(), String> {
        self.csv.scan(cols, &mut |r, cells| {
            let mut cells = cells.to_vec();
            cells.iter_mut().for_each(refine);
            f(r, &cells)
        })
    }

    fn scan_all(&mut self, f: &mut dyn FnMut(u32, &[Cell]) -> bool) -> Result<(), String> {
        self.csv.scan_all(&mut |r, cells| {
            let mut cells = cells.to_vec();
            cells.iter_mut().for_each(refine);
            f(r, &cells)
        })
    }

    fn check(&self) -> Result<(), String> {
        self.csv.check()
    }

    fn formula(&mut self, row: u32, col: usize) -> Result<Option<String>, String> {
        if self.formulas.is_none() {
            let f: FormulaMap = read_json(&self.formulas_path, MAX_FORMULAS_JSON)
                .map_err(|_| NO_FORMULAS.to_string())?;
            self.formulas = Some(f.cells);
        }
        let Ok(col) = u32::try_from(col) else { return Ok(None) };
        Ok(self.formulas.as_ref().and_then(|m| m.get(&(row, col)).cloned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::table::convert::SheetSel;
    use rust_xlsxwriter::{ExcelDateTime, Format, Formula, Workbook};

    // Only small, well formed files are converted in this process; hostile files are
    // tested through the sandboxed child (tests/table_sandbox.rs).
    fn convert_here(src: &Path, index: usize) -> (tempfile::TempDir, SheetSource) {
        let out = tempfile::tempdir().unwrap();
        convert::run(src, SheetSel::Index(index), out.path()).unwrap();
        let s = SheetSource::open_dir(out.path(), index).unwrap();
        (out, s)
    }

    fn tmp_xlsx(build: impl FnOnce(&mut Workbook)) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.xlsx");
        let mut wb = Workbook::new();
        build(&mut wb);
        wb.save(&p).unwrap();
        (dir, p)
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/table").join(name)
    }

    #[test]
    fn xlsx_values_dates_formulas() {
        let (_d, p) = tmp_xlsx(|wb| {
            let fmt = Format::new().set_num_format("yyyy-mm-dd");
            let fmt_t = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
            let ws = wb.add_worksheet();
            ws.write_string(0, 0, "nama").unwrap();
            ws.write_number(1, 1, 2).unwrap();
            ws.write_number(2, 1, 3).unwrap();
            ws.write_formula(3, 1, Formula::new("=SUM(B2:B3)").set_result("5")).unwrap();
            let d = ExcelDateTime::parse_from_str("2026-11-27").unwrap();
            ws.write_datetime_with_format(1, 2, &d, &fmt).unwrap();
            let dt = ExcelDateTime::parse_from_str("2026-11-27 09:30:00").unwrap();
            ws.write_datetime_with_format(2, 2, &dt, &fmt_t).unwrap();
            ws.write_boolean(1, 3, true).unwrap();
            ws.write_string(2, 3, "a,\"b\"\nc").unwrap();
        });
        let (_o, mut s) = convert_here(&p, 0);
        assert_eq!((s.rows(), s.cols()), (4, 4));
        let r = s.read(&[1, 2, 3], 0..4).unwrap();
        assert_eq!(r[0][2].text, "2026-11-27");
        assert_eq!(r[0][2].kind, 'd');
        assert_eq!(r[1][2].text, "2026-11-27 09:30:00");
        assert_eq!(r[1][2].kind, 'd');
        assert_eq!(r[2][1].text, "5");
        assert_eq!(r[2][1].kind, 'n');
        assert_eq!(r[0][3].kind, 'b');
        assert_eq!(r[1][3].text, "a,\"b\"\nc");
        assert_eq!(r[1][3].kind, 's');
        assert_eq!(s.formula(3, 1).unwrap().as_deref(), Some("=SUM(B2:B3)"));
        assert_eq!(s.formula(1, 1).unwrap(), None);
        assert!(!s.truncated() && s.note().is_none());
        assert_eq!(s.name(), "Sheet1");
    }

    #[test]
    fn names_and_bad_index() {
        let (_d, p) = tmp_xlsx(|wb| {
            wb.add_worksheet();
            wb.add_worksheet().set_name("Data 2026").unwrap();
        });
        let out = tempfile::tempdir().unwrap();
        convert::run(&p, SheetSel::Names, out.path()).unwrap();
        let names: Vec<String> = read_json(&out.path().join(convert::NAMES_FILE), 1 << 20).unwrap();
        assert_eq!(names, vec!["Sheet1", "Data 2026"]);
        assert_eq!(convert::run(&p, SheetSel::Index(9), out.path()).unwrap_err(), convert::NOT_FOUND);
    }

    #[test]
    fn offset_range_keeps_a1() {
        let (_d, p) = tmp_xlsx(|wb| {
            wb.add_worksheet().write_string(2, 2, "x").unwrap();
        });
        let (_o, mut s) = convert_here(&p, 0);
        assert_eq!((s.rows(), s.cols()), (3, 3));
        assert_eq!(s.read(&[2], 0..3).unwrap()[0][2].text, "x");
        assert_eq!(s.read(&[0], 0..3).unwrap()[0][0].kind, ' ');
        assert!(s.read(&[3], 0..1).is_err());
    }

    #[test]
    fn single_column_with_empty_rows() {
        let (_d, p) = tmp_xlsx(|wb| {
            let ws = wb.add_worksheet();
            ws.write_string(0, 0, "a").unwrap();
            ws.write_string(3, 0, "b").unwrap();
        });
        let (_o, mut s) = convert_here(&p, 0);
        assert_eq!((s.rows(), s.cols()), (4, 1));
        let r = s.read(&[1, 3], 0..1).unwrap();
        assert_eq!((r[0][0].kind, r[1][0].text.as_str()), (' ', "b"));
    }

    #[test]
    fn xls_and_ods_fixtures() {
        for name in ["sample.xls", "sample.ods"] {
            let (_o, mut s) = convert_here(&fixture(name), 0);
            assert_eq!(s.rows(), 4, "{name}");
            let r = s.read(&[0, 1], 0..3).unwrap();
            assert_eq!(r[0][0].text, "nama", "{name}");
            assert_eq!(r[1][0].text, "Alpha", "{name}");
            assert_eq!(r[1][1].text, "10", "{name}");
            assert_eq!(r[1][2].text, "2026-11-27", "{name}");
            assert_eq!(r[1][2].kind, 'd', "{name}");
        }
        let out = tempfile::tempdir().unwrap();
        convert::run(&fixture("sample.ods"), SheetSel::Names, out.path()).unwrap();
        let names: Vec<String> = read_json(&out.path().join(convert::NAMES_FILE), 1 << 20).unwrap();
        assert_eq!(names, vec!["Data", "Kosong"]);
    }

    #[test]
    fn missing_formulas_file_is_an_error_not_a_crash() {
        let (_d, p) = tmp_xlsx(|wb| {
            wb.add_worksheet().write_string(0, 0, "a").unwrap();
        });
        let (o, mut s) = convert_here(&p, 0);
        std::fs::remove_file(o.path().join(convert::formulas_file(0))).unwrap();
        assert_eq!(s.formula(0, 0).unwrap_err(), NO_FORMULAS);
        assert_eq!(s.read(&[0], 0..1).unwrap()[0][0].text, "a");
    }

    #[test]
    fn formula_map_is_capped() {
        let mut json = String::from("{\"cells\":[");
        for i in 0..MAX_FORMULAS + 5 {
            if i > 0 {
                json.push(',');
            }
            json.push_str(&format!("[{i},0,\"=1\"]"));
        }
        json.push_str("],\"truncated\":false}");
        let m: FormulaMap = serde_json::from_str(&json).unwrap();
        assert_eq!(m.cells.len(), MAX_FORMULAS);
        assert!(m.cells.contains_key(&(0, 0)) && !m.cells.contains_key(&(MAX_FORMULAS as u32, 0)));
    }

    #[test]
    fn reads_survive_a_pruned_cache_entry() {
        let (_d, p) = tmp_xlsx(|wb| {
            let ws = wb.add_worksheet();
            ws.write_string(0, 0, "a").unwrap();
            ws.write_string(1, 0, "b").unwrap();
        });
        let root = tempfile::tempdir().unwrap();
        let entry = root.path().join("entry");
        std::fs::create_dir(&entry).unwrap();
        convert::run(&p, SheetSel::Index(0), &entry).unwrap();
        let mut s = SheetSource::open_dir(&entry, 0).unwrap();
        // a live source keeps its directory out of prune
        crate::fs::table::sandbox::prune(root.path(), 0, &root.path().join("none"));
        assert!(entry.exists());
        // and still reads when the files are gone anyway (removed by another process)
        std::fs::remove_file(entry.join(convert::csv_file(0))).unwrap();
        assert_eq!(s.read(&[1], 0..1).unwrap()[0][0].text, "b");
        drop(s);
        crate::fs::table::sandbox::prune(root.path(), 0, &root.path().join("none"));
        assert!(!entry.exists());
    }

    #[test]
    fn kinds_are_restored() {
        let k = |t: &str| {
            let mut c = Cell { text: t.into(), kind: 's', truncated: false };
            refine(&mut c);
            c.kind
        };
        assert_eq!(k("2026-11-27"), 'd');
        assert_eq!(k("2026-11-27 09:30:00"), 'd');
        assert_eq!(k("2026-11-27T09:30:00.5"), 'd');
        assert_eq!(k("-12:00:00"), 'd');
        assert_eq!(k("123:04:05"), 'd');
        assert_eq!(k("#DIV/0!"), 'e');
        assert_eq!(k("FALSE"), 'b');
        assert_eq!(k("2026-1-27"), 's');
        assert_eq!(k("12:3:00"), 's');
        assert_eq!(k("halo"), 's');
    }
}
