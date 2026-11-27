use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

use csv::{ByteRecord, Position, ReaderBuilder};

use super::convert::{SourceStamp, CHANGED};
use super::source::{Cell, Source};
use super::{MAX_CSV_COLS, MAX_CSV_ROWS, MAX_TABLE_BYTES, TOO_LARGE};

const SNIFF_BYTES: usize = 64 * 1024;
const SNIFF_LINES: usize = 20;
const CANDIDATES: [u8; 4] = [b',', b';', b'\t', b'|'];
/// Longest cell text kept, in bytes of source.
pub const MAX_CELL_BYTES: usize = 32 * 1024;
const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Pick the delimiter from the first complete lines of `head` (quote-aware).
pub fn sniff_delimiter(head: &[u8]) -> u8 {
    let mut lines: Vec<[u32; 4]> = Vec::new();
    let mut cur = [0u32; 4];
    let mut in_quote = false;
    let mut seen = false;
    for &b in head {
        if b == b'"' {
            in_quote = !in_quote;
            seen = true;
        } else if b == b'\n' && !in_quote {
            lines.push(cur);
            cur = [0; 4];
            seen = false;
            if lines.len() == SNIFF_LINES {
                break;
            }
        } else if !in_quote {
            seen = true;
            if let Some(i) = CANDIDATES.iter().position(|&c| c == b) {
                cur[i] += 1;
            }
        }
    }
    if lines.is_empty() && seen {
        lines.push(cur);
    }
    let mut best: Option<(u32, usize)> = None; // (lines at mode, candidate idx)
    for i in 0..4 {
        let mut hist: std::collections::BTreeMap<u32, u32> = Default::default();
        for l in &lines {
            *hist.entry(l[i]).or_default() += 1;
        }
        // mode count; ties prefer the larger per-line count
        let Some((&mode, &score)) = hist.iter().max_by_key(|&(&c, &n)| (n, c)) else {
            continue;
        };
        if mode > 0 && best.map_or(true, |(s, _)| score > s) {
            best = Some((score, i));
        }
    }
    best.map_or(b',', |(_, i)| CANDIDATES[i])
}

#[derive(Debug, Clone)]
pub struct CsvIndex {
    /// Byte offset of record `i` in the file (BOM included in the offset).
    pub offsets: Vec<u32>,
    pub cols: usize,
    pub delimiter: u8,
    pub latin1: bool,
    pub bom: bool,
    pub truncated: bool,
}

pub fn build_index(path: &Path, delimiter: Option<u8>) -> Result<CsvIndex, String> {
    build_index_capped(path, delimiter, MAX_CSV_ROWS, MAX_TABLE_BYTES)
}

fn build_index_capped(
    path: &Path,
    delimiter: Option<u8>,
    max_rows: usize,
    max_bytes: u64,
) -> Result<CsvIndex, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    index_file(&file, delimiter, max_rows, max_bytes)
}

/// Indexes an open file from its start (the handle's offset is moved).
fn index_file(
    mut file: &File,
    delimiter: Option<u8>,
    max_rows: usize,
    max_bytes: u64,
) -> Result<CsvIndex, String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > max_bytes {
        return Err(TOO_LARGE.to_string());
    }
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    file.take(SNIFF_BYTES as u64)
        .read_to_end(&mut head)
        .map_err(|e| e.to_string())?;
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        return Err("File UTF-16 belum didukung".to_string());
    }
    let bom = head.starts_with(&BOM);
    let start = if bom { BOM.len() } else { 0 };
    let delimiter = delimiter.unwrap_or_else(|| sniff_delimiter(&head[start..]));
    file.seek(SeekFrom::Start(start as u64)).map_err(|e| e.to_string())?;

    let mut rdr = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(BufReader::new(file));
    let mut rec = ByteRecord::new();
    let mut idx = CsvIndex {
        offsets: Vec::with_capacity(((len / 8) as usize).min(1_000_000)),
        cols: 0,
        delimiter,
        latin1: false,
        bom,
        truncated: false,
    };
    while rdr.read_byte_record(&mut rec).map_err(|e| e.to_string())? {
        if idx.offsets.len() >= max_rows {
            idx.truncated = true;
            break;
        }
        let pos = rec.position().map_or(0, |p| p.byte()) + start as u64;
        idx.offsets.push(u32::try_from(pos).map_err(|_| TOO_LARGE.to_string())?);
        idx.cols = idx.cols.max(rec.len().min(MAX_CSV_COLS));
        if !idx.latin1 && rec.iter().any(|f| std::str::from_utf8(f).is_err()) {
            idx.latin1 = true;
        }
    }
    Ok(idx)
}

/// Pages through one CSV file. The handle opened for indexing stays open, so reads keep
/// seeing the indexed bytes even when the path is later removed or replaced (a pruned cache
/// entry, a file saved by rename). Rust's std opens files with `FILE_SHARE_DELETE` on
/// Windows, so the open handle never blocks deleting or replacing the file.
pub struct CsvSource {
    file: File,
    index: CsvIndex,
    /// Length and mtime of the open file before indexing.
    stamp: SourceStamp,
}

impl CsvSource {
    pub fn open(path: &Path, delimiter: Option<u8>) -> Result<Self, String> {
        Self::open_capped(path, delimiter, MAX_TABLE_BYTES)
    }

    /// CSV written by the spreadsheet converter: fixed delimiter, its own size cap.
    pub fn open_limited(path: &Path, delimiter: u8, max_bytes: u64) -> Result<Self, String> {
        Self::open_capped(path, Some(delimiter), max_bytes)
    }

    fn open_capped(path: &Path, delimiter: Option<u8>, max_bytes: u64) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let stamp = SourceStamp::of(&file.metadata().map_err(|e| e.to_string())?);
        let index = index_file(&file, delimiter, MAX_CSV_ROWS, max_bytes)?;
        let s = Self { file, index, stamp };
        s.check()?; // changed while indexing
        Ok(s)
    }

    pub fn index(&self) -> &CsvIndex {
        &self.index
    }

    fn reader(&self) -> Result<csv::Reader<BufReader<File>>, String> {
        let mut f = self.file.try_clone().map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        Ok(ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(self.index.delimiter)
            .from_reader(BufReader::new(f)))
    }

    fn cells(&self, rec: &ByteRecord, cols: &Range<usize>) -> Vec<Cell> {
        cols.clone()
            .map(|c| match rec.get(c) {
                Some(b) => make_cell(b, self.index.latin1),
                None => Cell::empty(),
            })
            .collect()
    }
}

fn make_cell(bytes: &[u8], latin1: bool) -> Cell {
    let truncated = bytes.len() > MAX_CELL_BYTES;
    let bytes = &bytes[..bytes.len().min(MAX_CELL_BYTES)];
    let mut text: String = if latin1 {
        bytes.iter().map(|&b| b as char).collect()
    } else {
        match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(e) if truncated => {
                // cut landed inside a multi-byte char: drop the partial tail
                std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or("").to_owned()
            }
            Err(_) => String::from_utf8_lossy(bytes).into_owned(),
        }
    };
    if truncated {
        text.push('\u{2026}');
        return Cell { text, kind: 's', truncated };
    }
    let kind = if text.is_empty() {
        ' '
    } else if is_number(&text) {
        'n'
    } else {
        's'
    };
    Cell { text, kind, truncated }
}

fn is_number(text: &str) -> bool {
    let t = text.trim();
    let body = t.trim_start_matches(['+', '-']);
    // f64::from_str also accepts "inf" / "nan"; those are text here
    matches!(body.bytes().next(), Some(b'0'..=b'9' | b'.')) && t.parse::<f64>().is_ok()
}

impl Source for CsvSource {
    fn rows(&self) -> usize {
        self.index.offsets.len()
    }

    fn cols(&self) -> usize {
        self.index.cols
    }

    fn read(&mut self, rows: &[u32], cols: Range<usize>) -> Result<Vec<Vec<Cell>>, String> {
        let mut rdr = self.reader()?;
        let mut rec = ByteRecord::new();
        let mut next: Option<u32> = None; // record the reader will yield next
        let mut out = Vec::with_capacity(rows.len());
        for &r in rows {
            let off = *self
                .index
                .offsets
                .get(r as usize)
                .ok_or_else(|| format!("baris {r} di luar tabel"))?;
            if next != Some(r) {
                let mut p = Position::new();
                p.set_byte(off as u64);
                rdr.seek(p).map_err(|e| e.to_string())?;
            }
            if !rdr.read_byte_record(&mut rec).map_err(|e| e.to_string())? {
                return Err(format!("baris {r} tidak terbaca"));
            }
            next = Some(r + 1);
            out.push(self.cells(&rec, &cols));
        }
        Ok(out)
    }

    fn scan(
        &mut self,
        cols: Range<usize>,
        f: &mut dyn FnMut(u32, &[Cell]) -> bool,
    ) -> Result<(), String> {
        let mut rdr = self.reader()?;
        let mut rec = ByteRecord::new();
        for r in 0..self.index.offsets.len() {
            if !rdr.read_byte_record(&mut rec).map_err(|e| e.to_string())? {
                break;
            }
            if !f(r as u32, &self.cells(&rec, &cols)) {
                break;
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        let md = self.file.metadata().map_err(|e| e.to_string())?;
        if SourceStamp::of(&md) != self.stamp {
            return Err(CHANGED.to_string());
        }
        Ok(())
    }

    fn scan_all(&mut self, f: &mut dyn FnMut(u32, &[Cell]) -> bool) -> Result<(), String> {
        let mut rdr = self.reader()?;
        let mut rec = ByteRecord::new();
        for r in 0..self.index.offsets.len() {
            if !rdr.read_byte_record(&mut rec).map_err(|e| e.to_string())? {
                break;
            }
            let end = rec.len().min(self.index.cols);
            if !f(r as u32, &self.cells(&rec, &(0..end))) {
                break;
            }
        }
        Ok(())
    }

    fn formula(&mut self, _row: u32, _col: usize) -> Result<Option<String>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn tmp(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hs-csv-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        File::create(&dir).unwrap().write_all(bytes).unwrap();
        dir
    }

    fn text(c: &Cell) -> &str {
        &c.text
    }

    #[test]
    fn sniffs_delimiters() {
        assert_eq!(sniff_delimiter(b"a,b,c\n1,2,3\n"), b',');
        assert_eq!(sniff_delimiter(b"a;b;c\n1;2,5;3\n"), b';');
        assert_eq!(sniff_delimiter(b"a\tb\n1\t2\n"), b'\t');
        assert_eq!(sniff_delimiter(b"a|b\n1|2\n"), b'|');
        assert_eq!(sniff_delimiter(b"\"x;y\",b\n\"1;2\",3\n"), b',');
        assert_eq!(sniff_delimiter(b"single\n"), b',');
    }

    #[test]
    fn bom_and_quoted_newlines() {
        let p = tmp("bom", "\u{feff}name,note\nA,\"two\nlines\"\nB,x\n".as_bytes());
        let mut s = CsvSource::open(&p, None).unwrap();
        assert_eq!(s.rows(), 3);
        assert_eq!(s.cols(), 2);
        assert!(s.index().bom);
        let r = s.read(&[0, 1, 2], 0..2).unwrap();
        assert_eq!(text(&r[0][0]), "name");
        assert_eq!(text(&r[1][1]), "two\nlines");
        assert_eq!(text(&r[2][0]), "B");
        // out-of-order access re-seeks correctly
        let r = s.read(&[2, 0], 0..1).unwrap();
        assert_eq!((text(&r[0][0]), text(&r[1][0])), ("B", "name"));
    }

    #[test]
    fn latin1_fallback_whole_file() {
        let mut b = "a,b\nnaïve,1\n".as_bytes().to_vec();
        b.extend_from_slice(b"caf\xE9,2\n");
        let p = tmp("latin1", &b);
        let mut s = CsvSource::open(&p, None).unwrap();
        assert!(s.index().latin1);
        let r = s.read(&[2], 0..1).unwrap();
        assert_eq!(text(&r[0][0]), "caf\u{e9}");
    }

    #[test]
    fn windowed_read_pads_and_slices() {
        let p = tmp("ragged", b"a,b,c\nd\ne,f,g\nh,i\nj,k,l\n");
        let mut s = CsvSource::open(&p, None).unwrap();
        assert_eq!((s.rows(), s.cols()), (5, 3));
        let r = s.read(&[1, 3], 1..3).unwrap();
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|row| row.len() == 2));
        assert_eq!(r[0][0].kind, ' ');
        assert_eq!(r[1][0].text, "i");
        assert_eq!(r[1][1].kind, ' ');
        // window beyond the last column pads too
        let r = s.read(&[0], 2..5).unwrap();
        assert_eq!(r[0].len(), 3);
        assert_eq!(r[0][0].text, "c");
    }

    #[test]
    fn number_kind() {
        let p = tmp("num", b"12,\" -3.5 \",1e3,12a,,inf\n");
        let mut s = CsvSource::open(&p, Some(b',')).unwrap();
        let k: String = s.read(&[0], 0..6).unwrap()[0].iter().map(|c| c.kind).collect();
        assert_eq!(k, "nnns s");
    }

    #[test]
    fn scan_visits_in_order_and_stops() {
        let p = tmp("scan", b"a\nb\nc\nd\n");
        let mut s = CsvSource::open(&p, None).unwrap();
        let mut seen = Vec::new();
        s.scan(0..1, &mut |r, cells| {
            seen.push((r, cells[0].text.clone()));
            r < 2
        })
        .unwrap();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[2], (2, "c".to_string()));
    }

    #[test]
    fn column_count_is_capped() {
        let wide = vec!["x"; MAX_CSV_COLS + 5].join(",");
        let p = tmp("wide", format!("{wide}\n1,2\n").as_bytes());
        let idx = build_index_capped(&p, None, 10, MAX_TABLE_BYTES).unwrap();
        assert_eq!(idx.cols, MAX_CSV_COLS);
    }

    #[test]
    fn row_cap_truncates() {
        let p = tmp("cap", b"1\n2\n3\n4\n");
        let idx = build_index_capped(&p, None, 3, MAX_TABLE_BYTES).unwrap();
        assert_eq!(idx.offsets.len(), 3);
        assert!(idx.truncated);
    }

    #[test]
    fn large_file_windowed_read() {
        let mut data = String::new();
        for i in 0..200_000 {
            data.push_str(&format!("{i},\"q{i}\",x\n"));
        }
        let p = tmp("big", data.as_bytes());
        let mut s = CsvSource::open(&p, None).unwrap();
        assert_eq!(s.rows(), 200_000);
        let r = s.read(&[150_000, 150_001, 7], 0..2).unwrap();
        assert_eq!(r[0][0].text, "150000");
        assert_eq!(r[1][1].text, "q150001");
        assert_eq!(r[2][0].text, "7");
    }

    #[test]
    fn huge_cell_is_truncated() {
        let mut d = b"a,".to_vec();
        d.extend(std::iter::repeat(b'x').take(1_000_000));
        d.extend_from_slice(b"\nb,\xc3\xa9\n");
        let p = tmp("hugecell", &d);
        let mut s = CsvSource::open(&p, None).unwrap();
        let r = s.read(&[0, 1], 0..2).unwrap();
        assert!(r[0][1].truncated);
        assert_eq!(r[0][1].kind, 's');
        assert_eq!(r[0][1].text.chars().count(), MAX_CELL_BYTES + 1);
        assert!(r[0][1].text.ends_with('\u{2026}'));
        assert!(!r[0][0].truncated && !r[1][1].truncated);
    }

    #[test]
    fn truncation_respects_char_boundary() {
        let mut d = vec![b'x'; MAX_CELL_BYTES - 1];
        d.extend("éééé".as_bytes());
        let p = tmp("boundary", &d);
        let mut s = CsvSource::open(&p, None).unwrap();
        let c = &s.read(&[0], 0..1).unwrap()[0][0];
        assert!(c.truncated);
        assert_eq!(c.text.chars().count(), MAX_CELL_BYTES - 1 + 1);
    }

    #[test]
    fn unterminated_quote_is_one_capped_record() {
        let mut d = b"a,\"".to_vec();
        d.extend(std::iter::repeat(b'y').take(500_000));
        let p = tmp("unterminated", &d);
        let mut s = CsvSource::open(&p, None).unwrap();
        assert_eq!(s.rows(), 1);
        let r = s.read(&[0], 0..2).unwrap();
        assert!(r[0][1].truncated);
        assert_eq!(r[0][0].text, "a");
    }

    #[test]
    fn utf16_bom_rejected() {
        for bom in [[0xFFu8, 0xFE], [0xFE, 0xFF]] {
            let p = tmp("utf16", &[&bom[..], b"a\x00,\x00b\x00"].concat());
            assert_eq!(build_index(&p, None).unwrap_err(), "File UTF-16 belum didukung");
        }
    }

    #[test]
    fn latin1_file_shows_utf8_rows_as_mojibake() {
        let mut b = "naïve,1\n".as_bytes().to_vec();
        b.extend_from_slice(b"caf\xE9,2\n");
        let p = tmp("mojibake", &b);
        let mut s = CsvSource::open(&p, None).unwrap();
        let r = s.read(&[0], 0..1).unwrap();
        assert_eq!(r[0][0].text, "na\u{c3}\u{af}ve");
    }

    #[test]
    fn crlf_blank_lines_no_trailing_newline() {
        let p = tmp("crlf", b"a,b\r\n1,2\r\n\r\n3,4");
        let mut s = CsvSource::open(&p, None).unwrap();
        // csv skips fully blank lines
        assert_eq!(s.rows(), 3);
        let r = s.read(&[0, 1, 2], 0..2).unwrap();
        assert_eq!(r[0][1].text, "b");
        assert_eq!(r[2][0].text, "3");
        assert_eq!(r[2][1].text, "4");
    }

    #[test]
    fn bom_with_scan_and_forced_delimiter() {
        let p = tmp("bomscan", "\u{feff}a;b\n1;2\n".as_bytes());
        let mut s = CsvSource::open(&p, Some(b';')).unwrap();
        assert_eq!(s.cols(), 2);
        let mut rows = Vec::new();
        s.scan(0..2, &mut |_, c| {
            rows.push(c[0].text.clone());
            true
        })
        .unwrap();
        assert_eq!(rows, ["a", "1"]);
        // forced delimiter overrides sniffing
        let p = tmp("forced", b"a,b;c\n1,2;3\n");
        let s = CsvSource::open(&p, Some(b';')).unwrap();
        assert_eq!(s.cols(), 2);
    }

    #[test]
    fn single_huge_line_without_newline() {
        let d = vec![b'z'; 8 * 1024 * 1024];
        let p = tmp("oneline", &d);
        let mut s = CsvSource::open(&p, None).unwrap();
        assert_eq!((s.rows(), s.cols()), (1, 1));
        assert!(s.read(&[0], 0..1).unwrap()[0][0].truncated);
    }

    #[test]
    fn reads_survive_removal_and_replacement() {
        let p = tmp("unlinked", b"a,b\nc,d\ne,f\n");
        let mut s = CsvSource::open(&p, None).unwrap();
        // replaced by rename (how editors and the converter save), then removed
        let other = tmp("unlinked-new", b"x\n");
        std::fs::rename(&other, &p).unwrap();
        std::fs::remove_file(&p).unwrap();
        let r = s.read(&[2, 0], 0..2).unwrap();
        assert_eq!((r[0][1].text.as_str(), r[1][0].text.as_str()), ("f", "a"));
        let mut n = 0;
        s.scan(0..1, &mut |_, _| {
            n += 1;
            true
        })
        .unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn scan_all_is_not_padded() {
        let p = tmp("scanall", b"a,b,c\nd\n");
        let mut s = CsvSource::open(&p, None).unwrap();
        let mut lens = Vec::new();
        s.scan_all(&mut |_, c| {
            lens.push(c.len());
            true
        })
        .unwrap();
        assert_eq!(lens, [3, 1]);
    }

    #[test]
    fn in_place_rewrite_is_detected() {
        let p = tmp("inplace", b"a\nb\nc\n");
        let s = CsvSource::open(&p, None).unwrap();
        assert!(s.check().is_ok());
        File::options().write(true).open(&p).unwrap().set_len(2).unwrap();
        assert_eq!(s.check().unwrap_err(), CHANGED);
    }

    #[test]
    fn too_large_rejected() {
        // sparse file just over the cap, no real disk use
        let p = tmp("huge", b"");
        File::options().write(true).open(&p).unwrap().set_len(MAX_TABLE_BYTES + 1).unwrap();
        assert_eq!(build_index(&p, None).unwrap_err(), TOO_LARGE);
    }
}
