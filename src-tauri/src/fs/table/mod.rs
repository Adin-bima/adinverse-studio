pub mod cache;
pub mod convert;
pub mod csv_src;
pub mod ops;
pub mod sandbox;
pub mod sheet_src;
pub mod source;

pub const MAX_TABLE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_CSV_ROWS: usize = 10_000_000;
/// Columns shown for a CSV (Excel's own limit); wider rows would exceed the grid's layout size.
pub const MAX_CSV_COLS: usize = 16_384;
pub const TOO_LARGE: &str = "File lebih dari 50 MB, tidak dibuka sebagai tabel";
/// Cells written by the spreadsheet converter (output cap; the rest is cut, see
/// `TRUNCATED_NOTE`).
pub const MAX_SHEET_CELLS: u64 = 2_000_000;
/// Bytes of the CSV written for one sheet.
pub const MAX_SHEET_CSV_BYTES: u64 = 128 * 1024 * 1024;
pub const SHEET_TOO_BIG: &str = "Sheet terlalu besar";
/// The sandboxed converter failed (memory or CPU limit, timeout, crash).
pub const SHEET_FAILED: &str = "Sheet terlalu besar atau rusak";
pub const TRUNCATED_NOTE: &str = "Ditampilkan 2.000.000 sel pertama";
