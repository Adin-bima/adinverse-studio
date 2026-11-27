import type { SearchHits, TableMeta } from './types';

export const ROW_H = 24;
export const HEADER_H = 26;
export const DEFAULT_COL_W = 120;
export const MIN_COL_W = 60;
export const MAX_COL_W = 800;
export const OVERSCAN = { rows: 8, cols: 3 };
export const PAGE_ROWS = 200;
export const PAGE_COLS = 50;
export const MAX_PAGES = 20;
export const MAX_REF_RUNS = 20;
/** Row lists longer than this are refused before sorting (same cap as `table_origin_rows`). */
export const MAX_REF_ROWS = 100_000;
/** Tallest scroll spacer we create; browsers stop laying out around 33.5 M px. */
export const MAX_SCROLL_PX = 15_000_000;

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

export function colName(i: number): string {
  let n = i;
  let s = '';
  do {
    s = String.fromCharCode(65 + (n % 26)) + s;
    n = Math.floor(n / 26) - 1;
  } while (n >= 0);
  return s;
}

export class ColumnLayout {
  private readonly starts: Float64Array;
  readonly count: number;
  readonly total: number;

  constructor(count: number, widths: ReadonlyMap<number, number>) {
    this.count = count;
    this.starts = new Float64Array(count + 1);
    let acc = 0;
    for (let i = 0; i < count; i++) {
      this.starts[i] = acc;
      const w = widths.get(i);
      acc += w === undefined ? DEFAULT_COL_W : clamp(w, MIN_COL_W, MAX_COL_W);
    }
    this.starts[count] = acc;
    this.total = acc;
  }

  x(i: number): number {
    return this.starts[clamp(i, 0, this.count)];
  }

  width(i: number): number {
    return this.starts[i + 1] - this.starts[i];
  }

  indexAt(px: number): number {
    if (this.count === 0) return 0;
    let lo = 0;
    let hi = this.count - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.starts[mid] <= px) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }
}

export type Win = { r0: number; r1: number; c0: number; c1: number };

export function visibleWindow(
  scrollTop: number, scrollLeft: number, viewW: number, viewH: number, rowCount: number, cols: ColumnLayout,
): Win {
  const r0 = Math.floor(scrollTop / ROW_H) - OVERSCAN.rows;
  const r1 = Math.ceil((scrollTop + viewH) / ROW_H) + OVERSCAN.rows;
  const c0 = cols.indexAt(scrollLeft) - OVERSCAN.cols;
  const c1 = cols.indexAt(scrollLeft + viewW - 1) + 1 + OVERSCAN.cols;
  return {
    r0: clamp(r0, 0, rowCount),
    r1: clamp(r1, 0, rowCount),
    c0: clamp(c0, 0, cols.count),
    c1: clamp(c1, 0, cols.count),
  };
}

export function pageKeys(win: Win): string[] {
  if (win.r1 <= win.r0 || win.c1 <= win.c0) return [];
  const keys: string[] = [];
  const pr1 = Math.floor((win.r1 - 1) / PAGE_ROWS);
  const pc1 = Math.floor((win.c1 - 1) / PAGE_COLS);
  for (let pr = Math.floor(win.r0 / PAGE_ROWS); pr <= pr1; pr++) {
    for (let pc = Math.floor(win.c0 / PAGE_COLS); pc <= pc1; pc++) keys.push(`${pr}:${pc}`);
  }
  return keys;
}

export class PageCache<T> {
  private readonly m = new Map<string, T>();
  constructor(private readonly max = MAX_PAGES) {}

  get(k: string): T | undefined {
    if (!this.m.has(k)) return undefined;
    const v = this.m.get(k) as T;
    this.m.delete(k);
    this.m.set(k, v);
    return v;
  }

  /** Like `get`, without counting as a use (for render reads). */
  peek(k: string): T | undefined {
    return this.m.get(k);
  }

  set(k: string, v: T): void {
    this.m.delete(k);
    this.m.set(k, v);
    while (this.m.size > this.max) {
      const oldest = this.m.keys().next().value as string;
      this.m.delete(oldest);
    }
  }

  clear(): void {
    this.m.clear();
  }

  get size(): number {
    return this.m.size;
  }
}

/**
 * Pages of the current generation, with the previous generation's pages kept readable
 * (render only) after a live reload, until a page of the new one lands. `get`/`set` only
 * ever see the current generation, so nothing stale is reused as data.
 */
export class GenPages<T> {
  private cur: PageCache<T>;
  private stale: PageCache<T> | null = null;
  constructor(private readonly max = MAX_PAGES) {
    this.cur = new PageCache<T>(max);
  }

  /** Current generation only; counts as a use. */
  get(k: string): T | undefined {
    return this.cur.get(k);
  }

  /** For rendering: the current page, else the previous generation's. */
  peek(k: string): T | undefined {
    return this.cur.peek(k) ?? this.stale?.peek(k);
  }

  /** Current generation only (data reads such as mentions). */
  peekCurrent(k: string): T | undefined {
    return this.cur.peek(k);
  }

  set(k: string, v: T): void {
    this.cur.set(k, v);
  }

  /** The first visible page of the new generation landed: drop the old pages. */
  landed(): void {
    this.stale = null;
  }

  /** New generation; `keepOld` keeps the previous pages for rendering until `landed`. */
  next(keepOld: boolean): void {
    this.stale = keepOld ? this.cur : null;
    this.cur = new PageCache<T>(this.max);
  }

  get size(): number {
    return this.cur.size;
  }
}

/** Scroll position after the viewer zoom changed from `from` to `to` (same content spot). */
export function rescaleScroll(pos: number, from: number, to: number): number {
  return from > 0 && to > 0 ? (pos * to) / from : pos;
}

export type Sel = { anchor: [number, number]; head: [number, number] };

export function selRect(s: Sel): Win {
  return {
    r0: Math.min(s.anchor[0], s.head[0]),
    r1: Math.max(s.anchor[0], s.head[0]) + 1,
    c0: Math.min(s.anchor[1], s.head[1]),
    c1: Math.max(s.anchor[1], s.head[1]) + 1,
  };
}

export function extendSel(s: Sel, cell: [number, number]): Sel {
  return { anchor: s.anchor, head: cell };
}

export function clampSel(s: Sel | null, rows: number, cols: number): Sel | null {
  if (!s || rows <= 0 || cols <= 0) return null;
  const c = (p: [number, number]): [number, number] => [clamp(p[0], 0, rows - 1), clamp(p[1], 0, cols - 1)];
  return { anchor: c(s.anchor), head: c(s.head) };
}

export function rowRuns(rows: number[]): [number, number][] {
  const sorted = [...new Set(rows)].sort((a, b) => a - b);
  const runs: [number, number][] = [];
  for (const r of sorted) {
    const last = runs[runs.length - 1];
    if (last && r === last[1] + 1) last[1] = r;
    else runs.push([r, r]);
  }
  return runs;
}

/** Sheet name as written before `!`: quoted when Excel would read it as something else. */
export function sheetRefName(name: string): string {
  const plain =
    /^[A-Za-z_][A-Za-z0-9_]*$/.test(name) &&
    !/^[A-Za-z]{1,3}\d+$/.test(name) &&
    !/^[Rr]\d*([Cc]\d*)?$/.test(name) &&
    !/^[Cc]\d*$/.test(name);
  return plain ? name : `'${name.replace(/'/g, "''")}'`;
}

/**
 * `rows`: 1-based file rows in any order. `runs` (already merged, ascending) replaces `rows`
 * when the caller knows the range is contiguous, so a whole column needs no row list.
 */
export function tableRef(o: {
  kind: 'csv' | 'sheet'; sheet: string; rows: number[]; runs?: [number, number][]; c0: number; c1: number; totalCols: number;
}): string | null {
  if (!o.runs && o.rows.length > MAX_REF_ROWS) return null;
  const runs = o.runs ?? rowRuns(o.rows);
  if (runs.length === 0 || runs.length > MAX_REF_RUNS) return null;
  if (o.kind === 'csv') {
    const rowsText = runs.map(([a, b]) => (a === b ? `${a}` : `${a}–${b}`)).join(', ');
    let out = `baris ${rowsText}`;
    if (!(o.c0 === 0 && o.c1 >= o.totalCols - 1)) {
      out += o.c0 === o.c1 ? ` kolom ${colName(o.c0)}` : ` kolom ${colName(o.c0)}–${colName(o.c1)}`;
    }
    return out;
  }
  const a = colName(o.c0);
  const b = colName(o.c1);
  const parts = runs.map(([r0, r1]) => (r0 === r1 && o.c0 === o.c1 ? `${a}${r0}` : `${a}${r0}:${b}${r1}`));
  return `${sheetRefName(o.sheet)}!${parts.join(',')}`;
}

export function previewCells(page: (r: number, c: number) => string | undefined, rect: Win): string[][] {
  const out: string[][] = [];
  for (let r = rect.r0; r < Math.min(rect.r1, rect.r0 + 6); r++) {
    const row: string[] = [];
    for (let c = rect.c0; c < Math.min(rect.c1, rect.c0 + 6); c++) {
      const v = page(r, c) ?? '';
      row.push(v.length > 40 ? `${cutAt(v, 40)}…` : v);
    }
    out.push(row);
  }
  return out;
}

/** First `n` UTF-16 units of `v`, one less when the cut would split a surrogate pair. */
function cutAt(v: string, n: number): string {
  const last = v.charCodeAt(n - 1);
  return v.slice(0, last >= 0xd800 && last <= 0xdbff ? n - 1 : n);
}

/**
 * Vertical scroll mapping. Up to `MAX_SCROLL_PX` the spacer is the real height; beyond,
 * the spacer is capped and scroll positions are scaled so the last row is still reachable.
 * "Virtual" = rows × ROW_H coordinates (what `visibleWindow` takes); "physical" = scrollTop.
 */
export function rowScroll(rowCount: number, viewH: number): {
  height: number; toVirtual: (top: number) => number; toPhysical: (top: number) => number;
} {
  const virtual = rowCount * ROW_H;
  if (virtual <= MAX_SCROLL_PX) return { height: virtual, toVirtual: (t) => t, toPhysical: (t) => t };
  const k = Math.max(1, virtual - viewH) / Math.max(1, MAX_SCROLL_PX - viewH);
  return { height: MAX_SCROLL_PX, toVirtual: (t) => t * k, toPhysical: (t) => t / k };
}

const fmtN = (n: number) => n.toLocaleString('id-ID');

/** Selection after a navigation key; null for other keys or an empty table. */
export function moveSel(
  s: Sel | null, key: string, shift: boolean, ctrl: boolean, o: { rows: number; cols: number; page: number },
): Sel | null {
  if (o.rows <= 0 || o.cols <= 0) return null;
  const nav = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown', 'Home', 'End'];
  if (!nav.includes(key)) return null;
  if (!s) return { anchor: [0, 0], head: [0, 0] };
  let [r, c] = s.head;
  const lastR = o.rows - 1;
  const lastC = o.cols - 1;
  switch (key) {
    case 'ArrowUp': r = ctrl ? 0 : r - 1; break;
    case 'ArrowDown': r = ctrl ? lastR : r + 1; break;
    case 'ArrowLeft': c = ctrl ? 0 : c - 1; break;
    case 'ArrowRight': c = ctrl ? lastC : c + 1; break;
    case 'PageUp': r -= o.page; break;
    case 'PageDown': r += o.page; break;
    case 'Home': c = 0; if (ctrl) r = 0; break;
    case 'End': c = lastC; if (ctrl) r = lastR; break;
  }
  const head: [number, number] = [clamp(r, 0, lastR), clamp(c, 0, lastC)];
  return shift ? { anchor: s.anchor, head } : { anchor: head, head };
}

/**
 * Status text for a selection. `rowA`/`rowB`: 1-based file rows of the first and last
 * selected display row, or null when they are not a plain range (sorted view).
 */
export function selStatus(kind: 'csv' | 'sheet', rect: Win, rowA: number | null, rowB: number | null): string {
  const n = `${fmtN((rect.r1 - rect.r0) * (rect.c1 - rect.c0))} sel`;
  if (rowA === null || rowB === null) return n;
  if (kind === 'csv') return `${rowA === rowB ? `baris ${rowA}` : `baris ${rowA}–${rowB}`} · ${n}`;
  const a = `${colName(rect.c0)}${rowA}`;
  const single = rowA === rowB && rect.c1 - rect.c0 === 1;
  return `${single ? a : `${a}:${colName(rect.c1 - 1)}${rowB}`} · ${n}`;
}

/** Toolbar note for a text table: delimiter and encoding, only where they differ from the default. */
export function tableInfo(meta: TableMeta, rel: string): string {
  if (meta.kind !== 'csv') return '';
  const parts: string[] = [];
  const def = /\.tsv$/i.test(rel) ? '\t' : ',';
  if (meta.delimiter && meta.delimiter !== def) {
    const d = meta.delimiter;
    parts.push(`Pemisah ${d === '\t' ? 'Tab' : d === ' ' ? 'Spasi' : d}`);
  }
  if (meta.encoding === 'latin-1') parts.push('Latin-1');
  return parts.join(' · ');
}

/** Search counter: `i dari n`, `Tidak ditemukan`, `n+` when the hit list is capped. */
export function searchCounter(i: number, hits: SearchHits | null): string {
  if (!hits) return '';
  if (hits.total === 0 || hits.hits.length === 0) return 'Tidak ditemukan';
  const n = hits.capped ? `${fmtN(hits.hits.length)}+` : fmtN(hits.total);
  return `${Math.max(0, i) + 1} dari ${n}`;
}
