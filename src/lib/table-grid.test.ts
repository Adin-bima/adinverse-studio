import { expect, test } from 'vitest';
import {
  ColumnLayout, GenPages, MAX_COL_W, MAX_REF_ROWS, MAX_SCROLL_PX, PageCache, ROW_H, clampSel, colName, extendSel, pageKeys, previewCells, rowRuns,
  moveSel, rescaleScroll, rowScroll, searchCounter, selRect, selStatus, sheetRefName, tableInfo, tableRef, visibleWindow,
} from './table-grid';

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
test('column layout clamps widths and finds index', () => {
  const l = new ColumnLayout(4, new Map([[1, 10], [2, 5000]]));
  expect([l.width(0), l.width(1), l.width(2)]).toEqual([120, 60, 800]);
  expect(l.x(2)).toBe(180);
  expect(l.total).toBe(120 + 60 + 800 + 120);
  expect([l.indexAt(0), l.indexAt(119), l.indexAt(120), l.indexAt(180), l.indexAt(99999)]).toEqual([0, 0, 1, 2, 3]);
});
test('empty table window', () => {
  expect(visibleWindow(0, 0, 100, 100, 0, new ColumnLayout(0, new Map()))).toEqual({ r0: 0, r1: 0, c0: 0, c1: 0 });
});
test('page cache is LRU-bounded', () => {
  const c = new PageCache<number>(2); c.set('a', 1); c.set('b', 2); c.get('a'); c.set('c', 3);
  expect([c.get('a'), c.get('b'), c.get('c'), c.size]).toEqual([1, undefined, 3, 2]);
  c.clear();
  expect(c.size).toBe(0);
});
test('page keys cover the window only', () => {
  expect(pageKeys({ r0: 190, r1: 210, c0: 0, c1: 10 })).toEqual(['0:0', '1:0']);
  expect(pageKeys({ r0: 0, r1: 0, c0: 0, c1: 0 })).toEqual([]);
});
test('references', () => {
  expect(tableRef({ kind: 'csv', sheet: '', rows: [3, 4, 5, 6, 7, 8, 9, 10], c0: 0, c1: 4, totalCols: 5 })).toBe('baris 3–10');
  expect(tableRef({ kind: 'csv', sheet: '', rows: [9, 3, 7, 8], c0: 1, c1: 3, totalCols: 5 })).toBe('baris 3, 7–9 kolom B–D');
  expect(tableRef({ kind: 'csv', sheet: '', rows: [3], c0: 1, c1: 1, totalCols: 5 })).toBe('baris 3 kolom B');
  expect(tableRef({ kind: 'sheet', sheet: 'Sheet1', rows: [2, 3, 4, 5, 6, 7, 8, 9, 10], c0: 0, c1: 2, totalCols: 9 })).toBe('Sheet1!A2:C10');
  expect(tableRef({ kind: 'sheet', sheet: 'Sheet1', rows: [3, 7, 8, 9], c0: 0, c1: 2, totalCols: 9 })).toBe('Sheet1!A3:C3,A7:C9');
  expect(tableRef({ kind: 'sheet', sheet: 'Data 2026', rows: [4], c0: 1, c1: 1, totalCols: 9 })).toBe("'Data 2026'!B4");
  expect(tableRef({ kind: 'sheet', sheet: "It's", rows: [1], c0: 0, c1: 0, totalCols: 9 })).toBe("'It''s'!A1");
  expect(tableRef({ kind: 'sheet', sheet: 'S', rows: Array.from({ length: 20 }, (_, i) => i * 2 + 1), c0: 0, c1: 0, totalCols: 1 })).not.toBeNull();
  expect(tableRef({ kind: 'sheet', sheet: 'S', rows: Array.from({ length: 21 }, (_, i) => i * 2 + 1), c0: 0, c1: 0, totalCols: 1 })).toBeNull();
});
test('row runs', () => {
  expect(rowRuns([5, 3, 4, 4, 9])).toEqual([[3, 5], [9, 9]]);
  expect(rowRuns([])).toEqual([]);
});
test('selection rect, extend, clamp', () => {
  expect(selRect({ anchor: [5, 3], head: [2, 4] })).toEqual({ r0: 2, r1: 6, c0: 3, c1: 5 });
  expect(extendSel({ anchor: [1, 1], head: [2, 2] }, [7, 0])).toEqual({ anchor: [1, 1], head: [7, 0] });
  expect(clampSel({ anchor: [2, 1], head: [50, 9] }, 10, 4)).toEqual({ anchor: [2, 1], head: [9, 3] });
  expect(clampSel({ anchor: [0, 0], head: [0, 0] }, 0, 0)).toBeNull();
  expect(clampSel(null, 5, 5)).toBeNull();
});
test('preview cells truncate', () => {
  const long = 'x'.repeat(50);
  const out = previewCells((r, c) => (r === 0 && c === 0 ? long : r === 1 ? undefined : `${r}${c}`), { r0: 0, r1: 10, c0: 0, c1: 10 });
  expect(out).toHaveLength(6);
  expect(out[0]).toHaveLength(6);
  expect(out[0][0]).toBe('x'.repeat(40) + '…');
  expect(out[1][0]).toBe('');
  expect(out[2][3]).toBe('23');
});

test('preview cut never splits a surrogate pair', () => {
  const v = 'x'.repeat(39) + '😀' + 'y';
  const out = previewCells(() => v, { r0: 0, r1: 1, c0: 0, c1: 1 });
  expect(out[0][0]).toBe('x'.repeat(39) + '…');
  expect(out[0][0].charCodeAt(38)).toBe(120);
});
test('sheet names that look like cells, numbers or R1C1 are quoted', () => {
  const q = (n: string) => sheetRefName(n);
  expect(q('Sheet1')).toBe('Sheet1');
  expect(q('Data_2026')).toBe('Data_2026');
  expect(q('')).toBe("''");
  expect(q('2026')).toBe("'2026'");
  expect(q('1abc')).toBe("'1abc'");
  expect(q('A1')).toBe("'A1'");
  expect(q('abc123')).toBe("'abc123'");
  expect(q('XFD1048576')).toBe("'XFD1048576'");
  expect(q('ABCD1')).toBe('ABCD1');
  expect(q('R1C1')).toBe("'R1C1'");
  expect(q('rc')).toBe("'rc'");
  expect(q('R')).toBe("'R'");
  expect(q('C')).toBe("'C'");
  expect(q('R2')).toBe("'R2'");
  expect(q('C12')).toBe("'C12'");
  expect(q('Rekap')).toBe('Rekap');
  expect(tableRef({ kind: 'sheet', sheet: 'A1', rows: [2], c0: 0, c1: 0, totalCols: 1 })).toBe("'A1'!A2");
});
test('tableRef refuses huge row lists before building runs', () => {
  const big = { length: MAX_REF_ROWS + 1 } as unknown as number[];
  // An array-like with no elements: building runs from it would throw or misbehave.
  expect(tableRef({ kind: 'csv', sheet: '', rows: big, c0: 0, c1: 0, totalCols: 1 })).toBeNull();
  expect(tableRef({ kind: 'csv', sheet: '', rows: [], runs: [[2, 1_000_001]], c0: 0, c1: 0, totalCols: 1 })).toBe('baris 2–1000001');
  expect(tableRef({ kind: 'sheet', sheet: 'S', rows: [], runs: Array.from({ length: 21 }, (_, i): [number, number] => [i * 3 + 1, i * 3 + 2]), c0: 0, c1: 0, totalCols: 1 })).toBeNull();
});
test('exactly 20 runs pass, 21 are refused', () => {
  const rows = (n: number) => Array.from({ length: n }, (_, i) => i * 2 + 1);
  expect(rowRuns(rows(20))).toHaveLength(20);
  const ok = tableRef({ kind: 'csv', sheet: '', rows: rows(20), c0: 0, c1: 0, totalCols: 1 });
  expect(ok?.split(', ')).toHaveLength(20);
  expect(tableRef({ kind: 'csv', sheet: '', rows: rows(21), c0: 0, c1: 0, totalCols: 1 })).toBeNull();
});
test('column layout uses float prefix sums and handles extremes', () => {
  const all = new ColumnLayout(16384, new Map(Array.from({ length: 16384 }, (_, i) => [i, 99999])));
  expect(all.total).toBe(16384 * MAX_COL_W);
  expect(all.width(16383)).toBe(MAX_COL_W);
  expect(all.indexAt(all.total + 1e9)).toBe(16383);
  const cols = new ColumnLayout(10, new Map());
  const w = visibleWindow(0, cols.total + 5000, 800, 600, 100, cols);
  expect(w.c1).toBe(10);
  expect(w.c0).toBeLessThan(w.c1);
  expect(w.c0).toBeGreaterThanOrEqual(0);
});
test('10 million rows: scroll is scaled under the browser limit and reaches the last row', () => {
  const rows = 10_000_000;
  const viewH = 600;
  const s = rowScroll(rows, viewH);
  expect(s.height).toBeLessThanOrEqual(MAX_SCROLL_PX);
  expect(s.toVirtual(0)).toBe(0);
  const bottom = s.toVirtual(s.height - viewH);
  expect(bottom).toBeCloseTo(rows * ROW_H - viewH, 3);
  const cols = new ColumnLayout(3, new Map());
  const win = visibleWindow(bottom, 0, 300, viewH, rows, cols);
  expect(win.r1).toBe(rows);
  expect(s.toPhysical(s.toVirtual(1234567))).toBeCloseTo(1234567, 3);
  const small = rowScroll(1000, viewH);
  expect(small.height).toBe(1000 * ROW_H);
  expect(small.toVirtual(500)).toBe(500);
  expect(rowScroll(0, viewH).height).toBe(0);
});

test('keyboard moves and extends the selection inside the table', () => {
  const o = { rows: 100, cols: 5, page: 20 };
  expect(moveSel(null, 'ArrowDown', false, false, o)).toEqual({ anchor: [0, 0], head: [0, 0] });
  const s = { anchor: [3, 1] as [number, number], head: [3, 1] as [number, number] };
  expect(moveSel(s, 'ArrowDown', false, false, o)).toEqual({ anchor: [4, 1], head: [4, 1] });
  expect(moveSel(s, 'ArrowRight', true, false, o)).toEqual({ anchor: [3, 1], head: [3, 2] });
  expect(moveSel(s, 'ArrowUp', false, true, o)?.head).toEqual([0, 1]);
  expect(moveSel(s, 'ArrowRight', false, true, o)?.head).toEqual([3, 4]);
  expect(moveSel(s, 'PageDown', false, false, o)?.head).toEqual([23, 1]);
  expect(moveSel(s, 'PageUp', false, false, o)?.head).toEqual([0, 1]);
  expect(moveSel(s, 'Home', false, false, o)?.head).toEqual([3, 0]);
  expect(moveSel(s, 'End', false, false, o)?.head).toEqual([3, 4]);
  expect(moveSel(s, 'Home', true, true, o)).toEqual({ anchor: [3, 1], head: [0, 0] });
  expect(moveSel(s, 'End', false, true, o)?.head).toEqual([99, 4]);
  expect(moveSel({ anchor: [99, 4], head: [99, 4] }, 'ArrowDown', false, false, o)?.head).toEqual([99, 4]);
  expect(moveSel(s, 'x', false, false, o)).toBeNull();
  expect(moveSel(s, 'ArrowDown', false, false, { rows: 0, cols: 0, page: 20 })).toBeNull();
});
test('status line for csv and sheets', () => {
  const rect = { r0: 0, r1: 9, c0: 0, c1: 3 };
  expect(selStatus('sheet', rect, 2, 10)).toBe('A2:C10 · 27 sel');
  expect(selStatus('csv', rect, 2, 10)).toBe('baris 2–10 · 27 sel');
  expect(selStatus('csv', { r0: 4, r1: 5, c0: 1, c1: 2 }, 7, 7)).toBe('baris 7 · 1 sel');
  expect(selStatus('sheet', { r0: 4, r1: 5, c0: 1, c1: 2 }, 7, 7)).toBe('B7 · 1 sel');
  expect(selStatus('sheet', rect, null, null)).toBe('27 sel');
  expect(selStatus('csv', { r0: 0, r1: 1000, c0: 0, c1: 2000 }, 1, 1000)).toBe('baris 1–1000 · 2.000.000 sel');
});
test('toolbar info shows only the non-default parts', () => {
  const m = { kind: 'csv' as const, sheets: [], sheet: 0, rows: 1, cols: 1, truncated: false };
  expect(tableInfo({ ...m, delimiter: ',', encoding: 'utf-8' }, 'a.csv')).toBe('');
  expect(tableInfo({ ...m, delimiter: ';', encoding: 'latin-1' }, 'a.csv')).toBe('Pemisah ; · Latin-1');
  expect(tableInfo({ ...m, delimiter: '\t', encoding: 'utf-8' }, 'a.csv')).toBe('Pemisah Tab');
  expect(tableInfo({ ...m, delimiter: '\t', encoding: 'utf-8' }, 'a.TSV')).toBe('');
  expect(tableInfo({ ...m, kind: 'sheet', delimiter: null, encoding: null }, 'a.xlsx')).toBe('');
});
test('search counter', () => {
  expect(searchCounter(0, null)).toBe('');
  expect(searchCounter(-1, { hits: [], total: 0, capped: false })).toBe('Tidak ditemukan');
  expect(searchCounter(2, { hits: [[0, 0], [1, 0], [2, 0]], total: 3, capped: false })).toBe('3 dari 3');
  const many = Array.from({ length: 10000 }, (_, i): [number, number] => [i, 0]);
  expect(searchCounter(0, { hits: many, total: 25000, capped: true })).toBe('1 dari 10.000+');
});

test('page cache peek does not refresh recency', () => {
  const c = new PageCache<number>(2); c.set('a', 1); c.set('b', 2);
  expect(c.peek('a')).toBe(1);
  c.set('c', 3);
  expect([c.peek('a'), c.peek('b'), c.peek('c')]).toEqual([undefined, 2, 3]);
});

test('reload keeps the old pages readable until a new visible page lands', () => {
  const g = new GenPages<string>();
  g.set('0:0', 'old');
  g.next(true);
  expect(g.get('0:0')).toBeUndefined();
  expect(g.peek('0:0')).toBe('old');
  expect(g.peekCurrent('0:0')).toBeUndefined();
  g.set('0:0', 'new');
  expect(g.peek('0:0')).toBe('new');
  g.set('1:0', 'x');
  g.landed();
  g.next(false);
  expect(g.peek('0:0')).toBeUndefined();
  g.set('0:0', 'a');
  g.next(true);
  g.landed();
  expect(g.peek('0:0')).toBeUndefined();
});

test('zoom change rescales the scroll position', () => {
  expect(rescaleScroll(300, 1, 2)).toBe(600);
  expect(rescaleScroll(300, 2, 1)).toBe(150);
  expect(rescaleScroll(0, 1, 1.5)).toBe(0);
  expect(rescaleScroll(300, 0, 2)).toBe(300);
});
