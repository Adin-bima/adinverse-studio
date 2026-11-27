//! Whole-table operations over a `Source`: sort permutation, search, TSV for the clipboard.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::Serialize;

use super::convert::CHANGED;
use super::source::Source;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHits {
    /// (display row, column), sorted.
    pub hits: Vec<(u32, u32)>,
    /// Every match, also those past the cap.
    pub total: usize,
    pub capped: bool,
}

fn number(t: &str) -> Option<f64> {
    let t = t.trim();
    let body = t.trim_start_matches(['+', '-']);
    // f64::from_str also accepts "inf" / "nan"; those sort as text
    if !matches!(body.bytes().next(), Some(b'0'..=b'9' | b'.')) {
        return None;
    }
    t.parse::<f64>().ok().filter(|f| f.is_finite())
}

fn digits(b: &[u8]) -> Option<u32> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(b).ok()?.parse().ok()
}

/// ISO date as written by the converter: `YYYY-MM-DD`, optionally ` ` or `T` and
/// `HH:MM:SS` with an optional fraction. Seconds since 0001-01-01.
fn date(t: &str) -> Option<f64> {
    let b = t.as_bytes();
    if b.len() < 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let d = chrono::NaiveDate::from_ymd_opt(
        i32::try_from(digits(b.get(0..4)?)?).ok()?,
        digits(b.get(5..7)?)?,
        digits(b.get(8..10)?)?,
    )?;
    let mut secs = f64::from(chrono::Datelike::num_days_from_ce(&d)) * 86_400.0;
    if b.len() > 10 {
        let rest = b.get(10..)?;
        if !matches!(rest.first(), Some(b' ' | b'T')) || rest.len() < 9 || rest[3] != b':' || rest[6] != b':' {
            return None;
        }
        let tm = chrono::NaiveTime::from_hms_opt(
            digits(rest.get(1..3)?)?,
            digits(rest.get(4..6)?)?,
            digits(rest.get(7..9)?)?,
        )?;
        let frac = match rest.get(9..) {
            Some([]) | None => 0.0,
            Some([b'.', f @ ..]) if !f.is_empty() && f.iter().all(u8::is_ascii_digit) => {
                std::str::from_utf8(rest.get(9..)?).ok()?.parse::<f64>().ok()?
            }
            _ => return None,
        };
        secs += f64::from(chrono::Timelike::num_seconds_from_midnight(&tm)) + frac;
    }
    Some(secs)
}

const TAG_NUM: u32 = u32::MAX;
const TAG_DATE: u32 = u32::MAX - 1;

/// One non-empty cell of the sort column in 16 bytes: `tag` is `TAG_NUM` / `TAG_DATE`
/// (`val` = f64 bits) or the text length (`val` = offset into `SortKeys::text`).
#[derive(Debug, Clone, Copy)]
struct SortEntry {
    rec: u32,
    tag: u32,
    val: u64,
}

/// Sort keys of one column: lowercased texts share one buffer; numbers and dates are f64;
/// empty cells are only listed (they always go last).
#[derive(Default)]
struct SortKeys {
    text: String,
    entries: Vec<SortEntry>,
    empties: Vec<u32>,
}

impl SortKeys {
    fn with_capacity(rows: usize) -> Self {
        SortKeys { text: String::new(), entries: Vec::with_capacity(rows), empties: Vec::new() }
    }

    fn push(&mut self, rec: u32, t: &str) {
        if t.is_empty() {
            self.empties.push(rec);
            return;
        }
        let (tag, val) = if let Some(f) = number(t) {
            (TAG_NUM, f.to_bits())
        } else if let Some(f) = date(t) {
            (TAG_DATE, f.to_bits())
        } else {
            let start = self.text.len();
            if t.is_ascii() {
                self.text.push_str(t);
                self.text[start..].make_ascii_lowercase();
            } else {
                self.text.extend(t.chars().flat_map(char::to_lowercase));
            }
            // cells are capped at 32 KiB, far below the tags
            let len = u32::try_from(self.text.len() - start).unwrap_or(TAG_DATE - 1).min(TAG_DATE - 1);
            (len, start as u64)
        };
        self.entries.push(SortEntry { rec, tag, val });
    }

    /// Heap bytes held (capacity based).
    #[cfg(test)]
    fn heap_bytes(&self) -> usize {
        self.text.capacity()
            + self.entries.capacity() * std::mem::size_of::<SortEntry>()
            + self.empties.capacity() * 4
    }
}

/// Rank: numbers, then dates, then text.
fn rank(tag: u32) -> u8 {
    match tag {
        TAG_NUM => 0,
        TAG_DATE => 1,
        _ => 2,
    }
}

fn text_of<'a>(buf: &'a str, e: &SortEntry) -> &'a [u8] {
    let start = usize::try_from(e.val).unwrap_or(usize::MAX);
    buf.as_bytes().get(start..start.saturating_add(e.tag as usize)).unwrap_or(&[])
}

fn cmp_entries(buf: &str, a: &SortEntry, b: &SortEntry) -> Ordering {
    match (rank(a.tag), rank(b.tag)) {
        (2, 2) => text_of(buf, a).cmp(text_of(buf, b)),
        (x, y) if x == y => f64::from_bits(a.val).total_cmp(&f64::from_bits(b.val)),
        (x, y) => x.cmp(&y),
    }
}

/// Numeric when both cells parse as numbers, ISO dates by time, else case-insensitive
/// text; numbers come before dates, dates before text. Empty cells are handled by the
/// caller.
pub fn compare_cells(a: &str, b: &str) -> Ordering {
    let mut k = SortKeys::default();
    k.push(0, a);
    k.push(1, b);
    match k.entries.as_slice() {
        [x, y] => cmp_entries(&k.text, x, y),
        _ => Ordering::Equal,
    }
}

/// Record indices in display order for a sort on `col`: one scan, stable, empty cells last
/// in both directions; with `header` record 0 is left out (it never moves). About 16 bytes
/// per row plus the lowercased text (and the stable sort's temporary half buffer).
/// `Err(CHANGED)` when the scan does not see every indexed record (file rewritten).
pub fn sort_perm(src: &mut dyn Source, col: usize, desc: bool, header: bool) -> Result<Vec<u32>, String> {
    let first = u32::from(header);
    let expected = src.rows().saturating_sub(usize::from(header));
    let mut keys = SortKeys::with_capacity(expected);
    src.scan(col..col.saturating_add(1), &mut |r, cells| {
        if r >= first {
            keys.push(r, cells.first().map_or("", |c| c.text.as_str()));
        }
        true
    })?;
    if keys.entries.len() + keys.empties.len() != expected {
        return Err(CHANGED.to_string());
    }
    let SortKeys { text, mut entries, empties } = keys;
    entries.sort_by(|a, b| {
        let o = cmp_entries(&text, a, b);
        if desc { o.reverse() } else { o }
    });
    drop(text);
    let mut perm = Vec::with_capacity(expected);
    perm.extend(entries.iter().map(|e| e.rec));
    drop(entries);
    perm.extend(empties);
    Ok(perm)
}

/// Case-insensitive substring match; `needle` is already lowercase.
fn contains_ci(hay: &str, needle: &str) -> bool {
    if hay.is_ascii() && needle.is_ascii() {
        let (h, n) = (hay.as_bytes(), needle.as_bytes());
        return n.len() <= h.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }
    hay.to_lowercase().contains(needle)
}

/// Case-insensitive substring search over all columns. `order` maps a record to its display
/// row (`None` = not shown, e.g. the header). Keeps the first `cap` hits in display order.
pub fn search(
    src: &mut dyn Source,
    order: &dyn Fn(u32) -> Option<u32>,
    query: &str,
    cap: usize,
) -> Result<SearchHits, String> {
    let needle = query.to_lowercase();
    if needle.is_empty() {
        return Ok(SearchHits { hits: Vec::new(), total: 0, capped: false });
    }
    // max-heap of the best `cap` hits: the largest is dropped when over the cap
    let mut heap: BinaryHeap<(u32, u32)> = BinaryHeap::with_capacity(cap.min(1 << 16) + 1);
    let mut total = 0usize;
    src.scan_all(&mut |r, cells| {
        let Some(row) = order(r) else { return true };
        for (c, cell) in cells.iter().enumerate() {
            if !cell.text.is_empty() && contains_ci(&cell.text, &needle) {
                total += 1;
                let hit = (row, c as u32);
                if heap.len() < cap {
                    heap.push(hit);
                } else if heap.peek().is_some_and(|&top| hit < top) {
                    heap.pop();
                    heap.push(hit);
                }
            }
        }
        true
    })?;
    let hits = heap.into_sorted_vec();
    Ok(SearchHits { capped: total > hits.len(), hits, total })
}

/// Tab separated text for the clipboard: fields holding a tab, line break or quote are
/// quoted with `""` escaping; rows joined with `\n`, no trailing newline.
pub fn to_tsv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, f) in row.iter().enumerate() {
            if j > 0 {
                out.push('\t');
            }
            if f.contains(['\t', '\n', '\r', '"']) {
                out.push('"');
                out.push_str(&f.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(f);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::table::csv_src::CsvSource;

    fn csv(bytes: &[u8]) -> (tempfile::TempDir, CsvSource) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.csv");
        std::fs::write(&p, bytes).unwrap();
        let s = CsvSource::open(&p, Some(b',')).unwrap();
        (d, s)
    }

    #[test]
    fn compare_is_numeric_aware() {
        assert_eq!(compare_cells("9", "10"), Ordering::Less);
        assert_eq!(compare_cells("b", "A"), Ordering::Greater);
        assert_eq!(compare_cells("2", "x"), Ordering::Less); // numbers before text
        assert_eq!(compare_cells("-1.5", " 2 "), Ordering::Less);
        assert_eq!(compare_cells("inf", "1"), Ordering::Greater); // "inf" is text
        assert_eq!(compare_cells("Éa", "éA"), Ordering::Equal);
    }

    #[test]
    fn sort_keeps_header_and_puts_empty_last() {
        let (_d, mut s) = csv(b"h\n3\n\"\"\n1\n2\n");
        assert_eq!(sort_perm(&mut s, 0, false, true).unwrap(), [3, 4, 1, 2]);
        assert_eq!(sort_perm(&mut s, 0, true, true).unwrap(), [1, 4, 3, 2]);
        // without header record 0 ("h", text) sorts after the numbers
        assert_eq!(sort_perm(&mut s, 0, false, false).unwrap(), [3, 4, 1, 0, 2]);
    }

    #[test]
    fn sort_is_stable_and_column_past_end_is_identity() {
        let (_d, mut s) = csv(b"b,1\na,2\nB,3\nA,4\n");
        // ties keep file order in both directions
        assert_eq!(sort_perm(&mut s, 0, false, false).unwrap(), [1, 3, 0, 2]);
        assert_eq!(sort_perm(&mut s, 0, true, false).unwrap(), [0, 2, 1, 3]);
        assert_eq!(sort_perm(&mut s, 9, false, false).unwrap(), [0, 1, 2, 3]);
    }

    #[test]
    fn dates_sort_by_time_between_numbers_and_text() {
        assert_eq!(compare_cells("2026-11-27", "2026-02-01"), Ordering::Greater);
        assert_eq!(compare_cells("2026-11-27 09:30:00", "2026-11-27"), Ordering::Greater);
        assert_eq!(compare_cells("2026-11-27T09:30:00.5", "2026-11-27 09:30:00"), Ordering::Greater);
        assert_eq!(compare_cells("99", "0001-01-01"), Ordering::Less);
        assert_eq!(compare_cells("2026-11-27", "a"), Ordering::Less);
        // not a valid date: text
        assert_eq!(compare_cells("2026-13-01", "2026-12-01"), Ordering::Greater);
        assert!(date("2026-13-01").is_none() && date("2026-11-27 9:30:00").is_none());
        assert!(date("2026-11-27 09:30:00.").is_none() && date("2026-11-27x").is_none());
    }

    #[test]
    fn sort_keys_stay_compact() {
        assert_eq!(std::mem::size_of::<SortEntry>(), 16);
        let n = 1_000_000;
        let mut k = SortKeys::with_capacity(n);
        let mut text_bytes = 0;
        for i in 0..n {
            let t = match i % 4 {
                0 => format!("{i}"),
                1 => "2026-11-27".to_string(),
                2 => String::new(),
                _ => format!("Nama{i}"),
            };
            if i % 4 == 3 {
                text_bytes += t.len();
            }
            k.push(i as u32, &t);
        }
        assert_eq!(k.text.len(), text_bytes);
        // 16 B per row (entries pre-sized for every row), 4 B per empty (x2 growth), text x2
        let bound = 16 * n + 8 * k.empties.len() + 2 * text_bytes;
        assert!(k.heap_bytes() <= bound, "{} > {bound}", k.heap_bytes());
    }

    #[test]
    fn truncated_file_during_sort_is_an_error_not_a_panic() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.csv");
        std::fs::write(&p, b"h\n3\n1\n2\n").unwrap();
        let mut s = CsvSource::open(&p, Some(b',')).unwrap();
        // rewritten in place after indexing: the open handle now sees fewer records
        std::fs::File::options().write(true).open(&p).unwrap().set_len(4).unwrap();
        assert_eq!(sort_perm(&mut s, 0, false, true).unwrap_err(), CHANGED);
        assert_eq!(s.check().unwrap_err(), CHANGED);
    }

    #[test]
    fn tsv_quotes_special_fields() {
        assert_eq!(
            to_tsv(&[vec!["a".into(), "b\tc".into()], vec!["say \"hi\"".into(), "x\ny".into()]]),
            "a\t\"b\tc\"\n\"say \"\"hi\"\"\"\t\"x\ny\""
        );
        assert_eq!(to_tsv(&[]), "");
        assert_eq!(to_tsv(&[vec!["r\rx".into(), String::new()]]), "\"r\rx\"\t");
    }

    #[test]
    fn search_finds_case_insensitive_in_display_order() {
        let (_d, mut s) = csv("h,x\nAlpha,beta\nGAMMA,alphabet\nÉcole,école\n".as_bytes());
        let order = |r: u32| r.checked_sub(1); // header hidden
        let h = search(&mut s, &order, "ALPHA", 10).unwrap();
        assert_eq!(h.hits, [(0, 0), (1, 1)]);
        assert_eq!((h.total, h.capped), (2, false));
        assert_eq!(search(&mut s, &order, "école", 10).unwrap().hits, [(2, 0), (2, 1)]);
        assert_eq!(search(&mut s, &order, "x", 10).unwrap().total, 0); // header not searched
        assert_eq!(search(&mut s, &order, "", 10).unwrap().total, 0);
        // reversed display order: hits follow display rows, the cap keeps the first ones
        let rev = |r: u32| r.checked_sub(1).map(|r| 2 - r);
        let h = search(&mut s, &rev, "a", 2).unwrap();
        assert_eq!(h.hits, [(1, 0), (1, 1)]);
        assert!(h.capped && h.total == 4);
    }
}
