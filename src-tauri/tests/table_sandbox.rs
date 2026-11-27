//! Runs the real `table-convert` child (adinverse-studio-cli) with a low memory limit. Hostile
//! files are only ever parsed by that child, never by this test process.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use adinverse_studio_lib::fs::table::cache::{SortReq, TableCache, ViewReq};
use adinverse_studio_lib::fs::table::sandbox::{Converter, Limits};
use adinverse_studio_lib::fs::table::source::Source;
use adinverse_studio_lib::fs::table::{SHEET_FAILED, TRUNCATED_NOTE};

/// Enough for small honest files (the child starts under 32 MiB), far below any bomb.
const TEST_MEM: u64 = 64 * 1024 * 1024;

fn converter(cache: &Path) -> Converter {
    Converter {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_adinverse-studio-cli")),
        cache_root: cache.to_path_buf(),
        limits: Limits { mem_bytes: TEST_MEM, cpu_secs: 10, wall: Duration::from_secs(20) },
        cache_cap: 500 * 1024 * 1024,
    }
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        w.start_file(*name, opt).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// Minimal hand-written xlsx: one sheet `S` with `sheet_data`, optional shared strings.
fn xlsx(dir: &Path, sheet_data: &str, shared: Option<&str>) -> PathBuf {
    let ct = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let wb = r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let wb_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;
    let sheet = format!(
        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{sheet_data}</sheetData></worksheet>"#
    );
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("xl/workbook.xml", wb.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ];
    let sst;
    if let Some(s) = shared {
        sst = format!(
            r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1"><si><t>{s}</t></si></sst>"#
        );
        entries.push(("xl/sharedStrings.xml", sst.as_bytes()));
    }
    let p = dir.join("t.xlsx");
    std::fs::write(&p, zip_of(&entries)).unwrap();
    p
}

fn ods(dir: &Path, table_body: &str) -> PathBuf {
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="Data">{table_body}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    let p = dir.join("t.ods");
    std::fs::write(
        &p,
        zip_of(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"),
            ("META-INF/manifest.xml", b"<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>"),
            ("content.xml", content.as_bytes()),
        ]),
    )
    .unwrap();
    p
}

/// Loads sheet 0 and requires a failure within `secs`.
fn assert_refused(c: &Converter, p: &Path, secs: u64) -> String {
    let t = Instant::now();
    let e = c.load_sheet(p, 0).err().expect("hostile sheet must be refused");
    assert!(t.elapsed() < Duration::from_secs(secs), "took {:?}", t.elapsed());
    e
}

#[test]
fn normal_xlsx_round_trip_and_cache_hit() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = xlsx(
        src.path(),
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>2</v></c><c r="C1"><f>B1*2</f><v>4</v></c></row><row r="3"><c r="B3" t="b"><v>1</v></c></row>"#,
        Some("nama"),
    );
    let c = converter(cache.path());
    assert_eq!(c.sheet_names(&p).unwrap(), vec!["S"]);
    let mut s = c.load_sheet(&p, 0).unwrap();
    assert_eq!((s.rows(), s.cols()), (3, 3));
    let r = s.read(&[0, 2], 0..3).unwrap();
    assert_eq!(r[0][0].text, "nama");
    assert_eq!((r[0][2].text.as_str(), r[0][2].kind), ("4", 'n'));
    assert_eq!((r[1][1].text.as_str(), r[1][1].kind), ("TRUE", 'b'));
    assert_eq!(s.formula(0, 2).unwrap().as_deref(), Some("=B1*2"));
    assert_eq!(s.formula(0, 1).unwrap(), None);
    assert_eq!(c.load_sheet(&p, 5).err().as_deref(), Some("Sheet tidak ditemukan"));
    // second load is served from the cache: works with a binary that cannot run
    let cached = Converter { exe: PathBuf::from("/nonexistent/bin"), ..converter(cache.path()) };
    assert_eq!(cached.load_sheet(&p, 0).unwrap().rows(), 3);
    // a changed file gets a new entry (and runs the child again)
    std::thread::sleep(Duration::from_millis(20));
    let p2 = xlsx(src.path(), r#"<row r="1"><c r="A1"><v>7</v></c></row>"#, None);
    assert_eq!(p2, p);
    assert!(cached.load_sheet(&p, 0).is_err());
    assert_eq!(c.load_sheet(&p, 0).unwrap().rows(), 1);
}

#[test]
fn ods_repeat_bomb_is_killed_by_the_limit() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let big = "a".repeat(1024 * 1024);
    let p = ods(
        src.path(),
        &format!(
            r#"<table:table-row><table:table-cell office:value-type="string" table:number-columns-repeated="16384"><text:p>{big}</text:p></table:table-cell></table:table-row>"#
        ),
    );
    let e = assert_refused(&converter(cache.path()), &p, 15);
    assert!(e.starts_with(SHEET_FAILED), "{e}");
}

#[test]
fn ods_row_repeat_bomb_is_killed_by_the_limit() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = ods(
        src.path(),
        r#"<table:table-row table:number-rows-repeated="50000"><table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="1000"/></table:table-row>"#,
    );
    let e = assert_refused(&converter(cache.path()), &p, 15);
    assert!(e.starts_with(SHEET_FAILED), "{e}");
}

#[test]
fn shared_string_clone_bomb_is_killed_by_the_limit() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let cells: String = (1..=2000).map(|r| format!(r#"<row r="{r}"><c r="A{r}" t="s"><v>0</v></c></row>"#)).collect();
    let p = xlsx(src.path(), &cells, Some(&"s".repeat(4 * 1024 * 1024)));
    let e = assert_refused(&converter(cache.path()), &p, 15);
    assert!(e.starts_with(SHEET_FAILED), "{e}");
}

#[test]
fn huge_bounding_box_is_killed_by_the_limit() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = xlsx(
        src.path(),
        r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1000000"><c r="Z1000000"><v>2</v></c></row>"#,
        None,
    );
    let e = assert_refused(&converter(cache.path()), &p, 15);
    assert!(e.starts_with(SHEET_FAILED), "{e}");
}

#[test]
fn formula_corner_bomb_never_takes_the_parent_down() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = xlsx(
        src.path(),
        r#"<row r="1"><c r="A1"><f>1+1</f></c></row><row r="1048576"><c r="XFD1048576"><f>1+1</f></c></row>"#,
        None,
    );
    let t = Instant::now();
    let r = converter(cache.path()).load_sheet(&p, 0);
    assert!(t.elapsed() < Duration::from_secs(15));
    // formula-only cells carry no value: the value grid stays empty, formulas are streamed
    let mut s = r.unwrap();
    assert_eq!(s.rows(), 0);
    assert_eq!(s.formula(1_048_575, 16_383).unwrap().as_deref(), Some("=1+1"));
}

#[test]
fn wide_honest_sheet_is_cut_at_the_cell_cap() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    // 2001 rows x 1000 cols bounding box = 2.001M cells, only two values
    let p = xlsx(
        src.path(),
        r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2001"><c r="ALL2001"><v>2</v></c></row>"#,
        None,
    );
    let c = Converter {
        limits: Limits { mem_bytes: 512 * 1024 * 1024, ..converter(cache.path()).limits },
        ..converter(cache.path())
    };
    let s = c.load_sheet(&p, 0).unwrap();
    assert_eq!((s.rows(), s.cols()), (2000, 1000));
    assert!(s.truncated());
    assert_eq!(s.note(), Some(TRUNCATED_NOTE));
}

#[test]
fn timeout_kills_the_child() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = xlsx(src.path(), r#"<row r="1"><c r="A1"><v>1</v></c></row>"#, None);
    let c = Converter {
        limits: Limits { wall: Duration::ZERO, ..converter(cache.path()).limits },
        ..converter(cache.path())
    };
    let e = c.load_sheet(&p, 0).err().unwrap();
    assert!(e.contains("waktu baca habis"), "{e}");
}

#[test]
fn garbage_file_gets_a_clear_error() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = src.path().join("x.xlsx");
    std::fs::write(&p, b"definitely not a workbook").unwrap();
    let e = converter(cache.path()).load_sheet(&p, 0).err().unwrap();
    assert_eq!(e, "File spreadsheet rusak");
}

#[test]
fn partial_cache_entry_is_a_miss_and_reconverts() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = xlsx(src.path(), r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row>"#, None);
    let c = converter(cache.path());
    assert_eq!(c.load_sheet(&p, 0).unwrap().rows(), 2);
    let dir = std::fs::read_dir(cache.path()).unwrap().next().unwrap().unwrap().path();
    // meta without its CSV is not a hit: a binary that cannot run proves the child is needed
    std::fs::remove_file(dir.join("0.csv")).unwrap();
    let broken = Converter { exe: PathBuf::from("/nonexistent/bin"), ..converter(cache.path()) };
    assert!(broken.load_sheet(&p, 0).is_err());
    assert!(!dir.join("0.json").exists(), "stale meta is removed");
    assert_eq!(c.load_sheet(&p, 0).unwrap().rows(), 2);
    // meta that does not parse is a miss as well
    std::fs::write(dir.join("0.json"), b"{not json").unwrap();
    assert_eq!(c.load_sheet(&p, 0).unwrap().rows(), 2);
}

fn two_sheet_xlsx(dir: &Path) -> PathBuf {
    let p = dir.join("two.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet().set_name("Data").unwrap();
    ws.write_string(0, 0, "nama").unwrap();
    ws.write_string(0, 1, "n").unwrap();
    ws.write_string(1, 0, "b").unwrap();
    ws.write_number(1, 1, 2).unwrap();
    ws.write_string(2, 0, "a").unwrap();
    ws.write_formula(2, 1, rust_xlsxwriter::Formula::new("=B2*2").set_result("4")).unwrap();
    wb.add_worksheet().set_name("Kedua").unwrap().write_string(0, 0, "x").unwrap();
    wb.save(&p).unwrap();
    p
}

#[test]
fn sheet_cache_holds_one_sheet() {
    let src = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let p = two_sheet_xlsx(src.path());
    let t = TableCache::with_converter(converter(cache.path()));
    let m = t.open(&p, 0).unwrap();
    assert_eq!((m.kind.as_str(), m.sheet, m.rows, m.cols), ("sheet", 0, 3, 2));
    assert_eq!(m.sheets, ["Data", "Kedua"]);
    assert_eq!((m.delimiter, m.encoding, m.truncated), (None, None, false));
    let view = ViewReq { sheet: 0, header: true, sort: Some(SortReq { col: 0, desc: false }) };
    let pg = t.page(&p, &view, 0, 10, 0, 2).unwrap();
    assert_eq!(pg.rows, [2, 1]);
    assert_eq!(pg.cells[0], ["a", "4"]);
    assert_eq!(pg.header, Some(vec!["nama".to_string(), "n".to_string()]));
    let cd = t.cell(&p, 0, 2, 1).unwrap();
    assert_eq!((cd.value.as_str(), cd.formula.as_deref()), ("4", Some("=B2*2")));
    let m1 = t.open(&p, 1).unwrap();
    assert_eq!((m1.sheet, m1.rows), (1, 1));
    assert_eq!(t.sheet_entries(), 1);
    assert_eq!(t.page(&p, &ViewReq { sheet: 1, header: false, sort: None }, 0, 5, 0, 5).unwrap().cells, [["x"]]);
    assert_eq!(t.open(&p, 7).unwrap_err(), "Sheet tidak ditemukan");
}

/// Release-mode budget check (`cargo test --release --test table_sandbox -- --ignored`).
#[test]
#[ignore]
fn perf_million_rows() {
    fn median(mut v: Vec<Duration>) -> Duration {
        v.sort();
        v[v.len() / 2]
    }
    // deterministic pseudo random offsets
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();

    // 1 000 000 x 8 CSV (about 40 MB)
    let csv = dir.path().join("big.csv");
    {
        let mut w = std::io::BufWriter::new(std::fs::File::create(&csv).unwrap());
        writeln!(w, "id,nama,kota,a,b,c,d,e").unwrap();
        for i in 1..1_000_000u64 {
            writeln!(w, "{i},nama{},kota{},{},{}.5,x{},{},y", i * 7919 % 100_003, i % 97, i % 1000, i % 313, i % 17, i * 31 % 1009).unwrap();
        }
    }
    let size = std::fs::metadata(&csv).unwrap().len();
    let t = TableCache::with_converter(converter(cache.path()));
    let start = Instant::now();
    let m = t.open(&csv, 0).unwrap();
    let open_csv = start.elapsed();
    assert_eq!((m.rows, m.cols), (1_000_000, 8));
    let plain = ViewReq { sheet: 0, header: true, sort: None };
    let pages = |t: &TableCache, p: &Path, view: &ViewReq, rows: usize, cols: usize, rnd: &mut dyn FnMut(usize) -> usize| {
        (0..20)
            .map(|_| {
                let (r, c) = (rnd(rows.saturating_sub(200).max(1)), rnd(cols.saturating_sub(50).max(1)));
                let s = Instant::now();
                let pg = t.page(p, view, r, 200, c, 50).unwrap();
                assert!(!pg.rows.is_empty());
                s.elapsed()
            })
            .collect::<Vec<_>>()
    };
    let page_csv = median(pages(&t, &csv, &plain, m.rows - 1, m.cols, &mut rnd));
    let sorted = ViewReq { sort: Some(SortReq { col: 1, desc: false }), ..plain };
    let s = Instant::now();
    t.page(&csv, &sorted, 0, 200, 0, 8).unwrap();
    let sort_csv = s.elapsed();
    let page_sorted = median(pages(&t, &csv, &sorted, m.rows - 1, m.cols, &mut rnd));
    std::fs::remove_file(&csv).unwrap();

    // 2 000 x 200 xlsx
    let xlsx = dir.path().join("wide.xlsx");
    {
        let mut wb = rust_xlsxwriter::Workbook::new();
        let ws = wb.add_worksheet();
        for r in 0..2000u32 {
            for c in 0..200u16 {
                if c % 2 == 0 {
                    ws.write_number(r, c, f64::from(r) * f64::from(c)).unwrap();
                } else {
                    ws.write_string(r, c, format!("r{r}c{c}")).unwrap();
                }
            }
        }
        wb.save(&xlsx).unwrap();
    }
    let s = Instant::now();
    let mx = t.open(&xlsx, 0).unwrap();
    let open_xlsx = s.elapsed();
    assert_eq!((mx.rows, mx.cols), (2000, 200));
    let page_xlsx = median(pages(&t, &xlsx, &plain, mx.rows - 1, mx.cols, &mut rnd));
    std::fs::remove_file(&xlsx).unwrap();

    println!(
        "PERF csv {size} B: open {open_csv:?}, page median {page_csv:?}, first sorted page (sort) {sort_csv:?}, sorted page median {page_sorted:?}; xlsx 2000x200: open {open_xlsx:?}, page median {page_xlsx:?}"
    );
    assert!(open_csv < Duration::from_secs(3), "open csv {open_csv:?}");
    assert!(page_csv < Duration::from_millis(50), "page csv {page_csv:?}");
    assert!(page_sorted < Duration::from_millis(50), "sorted page {page_sorted:?}");
    assert!(open_xlsx < Duration::from_secs(3), "open xlsx {open_xlsx:?}");
    assert!(page_xlsx < Duration::from_millis(50), "page xlsx {page_xlsx:?}");
}
