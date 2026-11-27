use std::ops::Range;

/// One displayed cell. `kind`: 's' string, 'n' number, 'd' date, 'b' bool, 'e' error, ' ' empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub kind: char,
    /// Text was cut at the per-cell cap.
    pub truncated: bool,
}

impl Cell {
    pub fn empty() -> Self {
        Cell { text: String::new(), kind: ' ', truncated: false }
    }
}

pub trait Source: Send {
    fn rows(&self) -> usize;
    fn cols(&self) -> usize;
    /// One `Vec<Cell>` per requested row, padded with empty cells to `cols.len()`.
    fn read(&mut self, rows: &[u32], cols: Range<usize>) -> Result<Vec<Vec<Cell>>, String>;
    /// Visit records in file order; stops when `f` returns false.
    fn scan(
        &mut self,
        cols: Range<usize>,
        f: &mut dyn FnMut(u32, &[Cell]) -> bool,
    ) -> Result<(), String>;
    /// Like `scan` over every column, but each record holds only its own cells (not padded
    /// to `cols()`): a ragged file with one very wide row stays cheap to search.
    fn scan_all(&mut self, f: &mut dyn FnMut(u32, &[Cell]) -> bool) -> Result<(), String> {
        let cols = self.cols();
        self.scan(0..cols, f)
    }
    /// `Err(CHANGED)` when the underlying file no longer matches what was indexed (it was
    /// rewritten in place); the caller then drops the source and opens the file again.
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
    fn formula(&mut self, row: u32, col: usize) -> Result<Option<String>, String>;
}
