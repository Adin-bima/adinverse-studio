<script module lang="ts">
	import type { TableSortReq } from '../lib/types';

	/** View choices per open file for this run of the app (not saved). */
	type TabUi = { header: boolean; sort: TableSortReq | null; widths: Map<number, number>; sheet: number };
	const tabUi = new Map<string, TabUi>();
	const UI_CAP = 64;
	let uidSeq = 0;

	function rememberUi(key: string, ui: TabUi) {
		tabUi.delete(key);
		tabUi.set(key, ui);
		while (tabUi.size > UI_CAP) tabUi.delete(tabUi.keys().next().value as string);
	}
</script>

<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { coalesced, fileChangeHandler } from '../lib/coalesce';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowUp01Icon, Cancel01Icon } from '@hugeicons/core-free-icons';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import {
		errorText,
		onFileChanged,
		tableCell,
		tableCopy,
		tableOpen,
		tableOriginRows,
		tablePage,
		tableSearch
	} from '../lib/api';
	import { menuPoint, openMenu } from '../lib/menu-store';
	import type { MenuModel } from '../lib/menus';
	import { toast } from '../lib/toast';
	import { isRawable } from '../lib/viewer-state';
	import {
		ColumnLayout,
		DEFAULT_COL_W,
		HEADER_H,
		MAX_COL_W,
		MAX_REF_ROWS,
		MIN_COL_W,
		PAGE_COLS,
		PAGE_ROWS,
		GenPages,
		rescaleScroll,
		ROW_H,
		clampSel,
		colName,
		moveSel,
		pageKeys,
		previewCells,
		rowScroll,
		searchCounter,
		selRect,
		selStatus,
		tableInfo,
		tableRef,
		visibleWindow,
		type Sel,
		type Win
	} from '../lib/table-grid';
	import type { SearchHits, TableMeta, TablePage, TableViewReq } from '../lib/types';

	let {
		root,
		rel,
		scroll,
		onScroll,
		onRaw
	}: { root: string; rel: string; scroll: number; onScroll: (top: number) => void; onRaw: () => void } = $props();

	// The pane re-creates this component per file, so root/rel are fixed for its lifetime.
	// svelte-ignore state_referenced_locally
	const uiKey = root + '\n' + rel;
	// svelte-ignore state_referenced_locally
	const rawable = isRawable(rel);
	// svelte-ignore state_referenced_locally
	const ui: TabUi = tabUi.get(uiKey) ?? { header: rawable, sort: null, widths: new Map(), sheet: 0 };
	rememberUi(uiKey, ui);
	const uid = `tv${++uidSeq}`;
	const REFUSED = 'Rentang terlalu terpecah setelah diurutkan. Kembalikan ke urutan asli dulu.';
	const fmt = (n: number) => n.toLocaleString('id-ID');

	let host: HTMLDivElement | undefined = $state();
	let scroller: HTMLDivElement | undefined = $state();
	let searchEl: HTMLInputElement | undefined = $state();

	let meta = $state<TableMeta | null>(null);
	let opening = $state(true);
	let failure = $state('');
	let removed = $state(false);
	let header = $state(ui.header);
	let sort = $state<TableSortReq | null>(ui.sort);
	let sheet = $state(ui.sheet);
	let widthsTick = $state(0);
	const widths = ui.widths;

	let clientW = $state(0);
	let clientH = $state(0);
	let scrollTop = $state(0);
	let scrollLeft = $state(0);
	let z = $state(1);

	let sel = $state<Sel | null>(null);
	let formula = $state<string | null>(null);

	let searchOpen = $state(false);
	let query = $state('');
	let hits = $state.raw<SearchHits | null>(null);
	let hitIdx = $state(-1);
	let hitSet = $state.raw<Set<number>>(new Set());

	// Pages: plain (non-reactive) cache; `cacheTick` re-renders when a visible page lands.
	const cache = new GenPages<TablePage>();
	const inflight = new Set<string>();
	const failed = new Set<string>();
	let gen = 0;
	let cacheTick = $state(0);
	// Bumped with every generation so effects that keyed only on the selection refetch.
	let reloadTick = $state(0);

	let dead = false;
	let openReq = 0;
	let searchReq = 0;
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let raf = 0;
	let unlisten: (() => void) | null = null;
	let origin: { gen: number; r0: number; r1: number; rows: number[] } | null = null;

	const hdr = $derived(header ? 1 : 0);
	const rowsN = $derived(meta ? Math.max(0, meta.rows - hdr) : 0);
	const colsN = $derived(meta?.cols ?? 0);
	const cols = $derived.by(() => {
		void widthsTick;
		return new ColumnLayout(colsN, widths);
	});
	const gutter = $derived(Math.max(44, String(meta?.rows ?? 0).length * 8 + 18));
	const viewW = $derived(Math.max(0, clientW / z - gutter));
	const viewH = $derived(Math.max(0, clientH / z - HEADER_H));
	const rs = $derived(rowScroll(rowsN, viewH));
	const pt = $derived(scrollTop / z);
	const vTop = $derived(rs.toVirtual(pt));
	const sl = $derived(scrollLeft / z);
	// Same window → same object, so a scroll inside the overscan re-renders nothing.
	let lastWin: Win = { r0: 0, r1: 0, c0: 0, c1: 0 };
	const win = $derived.by(() => {
		const w = visibleWindow(vTop, sl, viewW, viewH, rowsN, cols);
		const p = lastWin;
		if (w.r0 === p.r0 && w.r1 === p.r1 && w.c0 === p.c0 && w.c1 === p.c1) return p;
		lastWin = w;
		return w;
	});
	/** Extra row offset while the spacer is scaled (0 below `MAX_SCROLL_PX`). */
	const shift = $derived(pt - vTop);
	const view = $derived<TableViewReq>({ sheet, header, sort });
	const rect = $derived(sel ? selRect(sel) : null);
	const info = $derived(meta ? tableInfo(meta, rel) : '');
	// svelte-ignore state_referenced_locally
	const name = rel.split('/').pop() ?? rel;

	/** Page holding display row `r`, column `c` (no recency refresh). */
	function pageOf(r: number, c: number): TablePage | undefined {
		return cache.peek(`${Math.floor(r / PAGE_ROWS)}:${Math.floor(c / PAGE_COLS)}`);
	}

	/** 1-based file row of display row `r`, or null while its page is not loaded (sorted view). */
	function fileRow(r: number): number | null {
		if (!sort) return r + hdr + 1;
		const b0 = Math.floor(win.c0 / PAGE_COLS);
		const b1 = Math.floor(Math.max(win.c1 - 1, win.c0) / PAGE_COLS);
		for (let b = b0; b <= b1; b++) {
			const rec = pageOf(r, b * PAGE_COLS)?.rows[r % PAGE_ROWS];
			if (rec !== undefined) return rec + 1;
		}
		const rec = pageOf(r, 0)?.rows[r % PAGE_ROWS];
		return rec === undefined ? null : rec + 1;
	}

	type ColVis = { c: number; x: number; w: number; label: string; tip: string };
	type RowVis = { r: number; top: number; num: string; texts: string[]; kinds: string[] };

	const colsVis = $derived.by((): ColVis[] => {
		void cacheTick;
		const out: ColVis[] = [];
		for (let c = win.c0; c < win.c1; c++) {
			const letter = colName(c);
			let label = letter;
			if (header) {
				const p = pageOf(win.r0, c) ?? findHeaderPage(c);
				label = p?.header?.[c % PAGE_COLS] ?? '';
			}
			out.push({ c, x: gutter + cols.x(c), w: cols.width(c), label, tip: header ? letter : '' });
		}
		return out;
	});

	function findHeaderPage(c: number): TablePage | undefined {
		for (const k of pageKeys(win)) {
			const p = cache.peek(k);
			if (p?.header && Number(k.split(':')[1]) === Math.floor(c / PAGE_COLS)) return p;
		}
		return undefined;
	}

	const rowsVis = $derived.by((): RowVis[] => {
		void cacheTick;
		const out: RowVis[] = [];
		for (let r = win.r0; r < win.r1; r++) {
			const texts: string[] = [];
			const kinds: string[] = [];
			let page: TablePage | undefined;
			let band = -1;
			for (let c = win.c0; c < win.c1; c++) {
				const b = Math.floor(c / PAGE_COLS);
				if (b !== band) {
					band = b;
					page = pageOf(r, c);
				}
				const i = r % PAGE_ROWS;
				const j = c % PAGE_COLS;
				texts.push(page?.cells[i]?.[j] ?? '');
				kinds.push(page?.kinds[i]?.[j] ?? ' ');
			}
			const n = fileRow(r);
			out.push({ r, top: HEADER_H + shift + r * ROW_H, num: n === null ? '' : String(n), texts, kinds });
		}
		return out;
	});

	// Fetch every missing visible page once; stale generations are dropped on arrival.
	$effect(() => {
		void cacheTick;
		if (!meta || opening) return;
		const v = view;
		const keys = pageKeys(win);
		// A failed page is retried once it scrolls out of the window and back in.
		for (const k of failed) if (!keys.includes(k)) failed.delete(k);
		for (const k of keys) {
			// `get` marks visible pages as used, so the LRU evicts pages scrolled past first.
			if (cache.get(k) || inflight.has(k) || failed.has(k)) continue;
			fetchPage(k, v, gen);
		}
	});

	function fetchPage(k: string, v: TableViewReq, g: number) {
		const [pr, pc] = k.split(':').map(Number);
		inflight.add(k);
		tablePage(root, rel, v, pr * PAGE_ROWS, PAGE_ROWS, pc * PAGE_COLS, PAGE_COLS).then(
			(p) => {
				if (dead || g !== gen) return;
				inflight.delete(k);
				cache.set(k, p);
				if (pageKeys(win).includes(k)) {
					cache.landed();
					cacheTick++;
				}
			},
			() => {
				// A page failing mid-rewrite of the file is retried after the next reload.
				if (dead || g !== gen) return;
				inflight.delete(k);
				failed.add(k);
			}
		);
	}

	/** New generation: anything requested for the old view is ignored when it arrives. */
	function bump(keepOld = false) {
		gen++;
		cache.next(keepOld);
		inflight.clear();
		failed.clear();
		origin = null;
		reloadTick++;
		cacheTick++;
	}

	function saveUi() {
		ui.header = header;
		ui.sort = sort;
		ui.sheet = sheet;
		rememberUi(uiKey, ui);
	}

	async function open(showOpening: boolean) {
		const mine = ++openReq;
		if (showOpening) opening = true;
		try {
			const m = await tableOpen(root, rel, sheet);
			if (dead || mine !== openReq) return;
			// a live reload keeps showing the old cells until the new ones arrive
			const live = !showOpening && meta !== null && !failure;
			meta = m;
			sheet = m.sheet;
			failure = '';
			removed = false;
			bump(live);
			sel = clampSel(sel, rowsN, colsN);
			if (query) void runSearch(false);
		} catch (e) {
			if (dead || mine !== openReq) return;
			failure = errorText(e);
		} finally {
			if (mine === openReq) opening = false;
		}
	}

	function onScrollEvent() {
		if (raf) return;
		raf = requestAnimationFrame(() => {
			raf = 0;
			if (!scroller) return;
			scrollTop = scroller.scrollTop;
			scrollLeft = scroller.scrollLeft;
		});
	}

	function readZoom() {
		if (!host) return;
		const v = parseFloat(getComputedStyle(host).getPropertyValue('--viewer-zoom'));
		const nz = Number.isFinite(v) && v > 0 ? v : 1;
		if (nz === z) return;
		const old = z;
		z = nz;
		// keep the same content spot under the viewport once the spacer has the new size
		if (!scroller) return;
		const [t, l] = [scroller.scrollTop, scroller.scrollLeft];
		void tick().then(() => {
			if (!scroller || dead) return;
			scroller.scrollTop = rescaleScroll(t, old, nz);
			scroller.scrollLeft = rescaleScroll(l, old, nz);
			onScrollEvent();
		});
	}

	function measure() {
		if (!scroller) return;
		readZoom();
		clientW = scroller.clientWidth;
		clientH = scroller.clientHeight;
	}

	$effect(() => {
		const el = scroller;
		if (!el) return;
		measure();
		const ro = new ResizeObserver(measure);
		ro.observe(el);
		// Viewer zoom is a CSS variable on the viewer area; follow its changes.
		const zoomHost = el.closest('[data-zoom-viewer]');
		const mo = zoomHost ? new MutationObserver(readZoom) : null;
		if (zoomHost) mo?.observe(zoomHost, { attributes: true, attributeFilter: ['style'] });
		return () => {
			ro.disconnect();
			mo?.disconnect();
		};
	});

	// A burst of change events costs at most one extra open (each one re-indexes the file).
	const reopen = coalesced(() => open(false));

	onMount(async () => {
		try {
			const un = await onFileChanged(
				fileChangeHandler(root, rel, {
					removed: () => {
						openReq++;
						opening = false;
						removed = true;
					},
					changed: () => void reopen()
				})
			);
			if (dead) un();
			else unlisten = un;
		} catch {
			// Live reload is unavailable; the first open must still run.
		}
		await open(true);
		await tick();
		if (scroller && !dead) {
			scroller.scrollTop = scroll;
			onScrollEvent();
		}
	});

	onDestroy(() => {
		dead = true;
		unlisten?.();
		if (raf) cancelAnimationFrame(raf);
		clearTimeout(searchTimer);
		stopDrag();
		onScroll(scroller?.scrollTop ?? scrollTop);
	});

	// --- navigation -------------------------------------------------------------

	function reveal(cell: [number, number]) {
		if (!scroller) return;
		const [r, c] = cell;
		const top = r * ROW_H;
		let vt = vTop;
		if (top < vt) vt = top;
		else if (top + ROW_H > vt + viewH) vt = top + ROW_H - viewH;
		const x = cols.x(c);
		const w = cols.width(c);
		let s = sl;
		if (x < s) s = x;
		else if (x + w > s + viewW) s = Math.min(x, x + w - viewW);
		scroller.scrollTop = rs.toPhysical(vt) * z;
		scroller.scrollLeft = s * z;
	}

	function selectAll() {
		if (rowsN > 0 && colsN > 0) sel = { anchor: [0, 0], head: [rowsN - 1, colsN - 1] };
	}

	function gridKey(e: KeyboardEvent) {
		const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
		const k = e.key.toLowerCase();
		if (mod && !e.shiftKey && k === 'c') {
			e.preventDefault();
			void copy();
			return;
		}
		if (mod && !e.shiftKey && k === 'a') {
			e.preventDefault();
			selectAll();
			return;
		}
		if (e.key === 'Escape') {
			if (searchOpen) closeSearch();
			else if (sel) sel = { anchor: sel.head, head: sel.head };
			return;
		}
		if (e.altKey) return;
		const page = Math.max(1, Math.floor(viewH / ROW_H) - 1);
		const next = moveSel(sel, e.key, e.shiftKey, e.ctrlKey || e.metaKey, { rows: rowsN, cols: colsN, page });
		if (!next) return;
		e.preventDefault();
		sel = next;
		reveal(next.head);
	}

	function rootKey(e: KeyboardEvent) {
		if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f') {
			e.preventDefault();
			openSearch();
		}
	}

	// --- pointer selection --------------------------------------------------------

	type Zone = 'cell' | 'col' | 'row' | 'corner';
	let drag: { zone: Zone; x: number; y: number } | null = null;
	let dragRaf = 0;

	function hit(cx: number, cy: number): { zone: Zone; r: number; c: number } | null {
		if (!scroller || rowsN === 0 || colsN === 0) return null;
		const b = scroller.getBoundingClientRect();
		const x = (cx - b.left) / z;
		const y = (cy - b.top) / z;
		const inHead = y < HEADER_H;
		const inGutter = x < gutter;
		const r = Math.max(0, Math.min(rowsN - 1, Math.floor((vTop + y - HEADER_H) / ROW_H)));
		const c = Math.max(0, Math.min(colsN - 1, cols.indexAt(sl + x - gutter)));
		const zone: Zone = inHead && inGutter ? 'corner' : inHead ? 'col' : inGutter ? 'row' : 'cell';
		return { zone, r, c };
	}

	function selectFor(zone: Zone, r: number, c: number, extend: boolean) {
		const last = rowsN - 1;
		const lastC = colsN - 1;
		if (zone === 'corner') return selectAll();
		if (zone === 'col') {
			const a = extend && sel ? sel.anchor[1] : c;
			sel = { anchor: [0, a], head: [last, c] };
		} else if (zone === 'row') {
			const a = extend && sel ? sel.anchor[0] : r;
			sel = { anchor: [a, 0], head: [r, lastC] };
		} else sel = extend && sel ? { anchor: sel.anchor, head: [r, c] } : { anchor: [r, c], head: [r, c] };
	}

	function gridDown(e: PointerEvent) {
		if (e.button !== 0 || !scroller) return;
		const b = scroller.getBoundingClientRect();
		// Clicks on the scrollbars are not cell clicks.
		if (e.clientX - b.left >= scroller.clientWidth || e.clientY - b.top >= scroller.clientHeight) return;
		const h = hit(e.clientX, e.clientY);
		scroller.focus({ preventScroll: true });
		if (!h) return;
		e.preventDefault();
		selectFor(h.zone, h.r, h.c, e.shiftKey);
		if (h.zone === 'corner') return;
		drag = { zone: h.zone, x: e.clientX, y: e.clientY };
		scroller.setPointerCapture(e.pointerId);
		dragRaf = requestAnimationFrame(dragStep);
	}

	function gridMove(e: PointerEvent) {
		if (!drag) return;
		drag.x = e.clientX;
		drag.y = e.clientY;
	}

	/** While dragging: extend to the pointer and scroll when it is near or past an edge. */
	function dragStep() {
		dragRaf = 0;
		if (!drag || !scroller || !sel) return;
		const b = scroller.getBoundingClientRect();
		const edge = 24;
		const top = b.top + HEADER_H * z;
		const left = b.left + gutter * z;
		const right = b.left + scroller.clientWidth;
		const bottom = b.top + scroller.clientHeight;
		let dy = 0;
		let dx = 0;
		if (drag.zone !== 'col') {
			if (drag.y < top + edge) dy = -Math.min(60, top + edge - drag.y);
			else if (drag.y > bottom - edge) dy = Math.min(60, drag.y - (bottom - edge));
		}
		if (drag.zone !== 'row') {
			if (drag.x < left + edge) dx = -Math.min(60, left + edge - drag.x);
			else if (drag.x > right - edge) dx = Math.min(60, drag.x - (right - edge));
		}
		if (dy) scroller.scrollTop += dy;
		if (dx) scroller.scrollLeft += dx;
		const cx = Math.max(left + 1, Math.min(right - 1, drag.x));
		const cy = Math.max(top + 1, Math.min(bottom - 1, drag.y));
		const h = hit(cx, cy);
		if (h) {
			const head: [number, number] =
				drag.zone === 'col' ? [rowsN - 1, h.c] : drag.zone === 'row' ? [h.r, colsN - 1] : [h.r, h.c];
			if (head[0] !== sel.head[0] || head[1] !== sel.head[1]) sel = { anchor: sel.anchor, head };
		}
		dragRaf = requestAnimationFrame(dragStep);
	}

	function stopDrag() {
		drag = null;
		if (dragRaf) cancelAnimationFrame(dragRaf);
		dragRaf = 0;
	}

	// --- columns: resize and sort -------------------------------------------------

	let resizing: { c: number; x: number; w: number } | null = null;

	function resizeDown(e: PointerEvent, c: number) {
		e.stopPropagation();
		e.preventDefault();
		resizing = { c, x: e.clientX, w: cols.width(c) };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	function resizeEnd() {
		resizing = null;
	}

	function resizeMove(e: PointerEvent) {
		if (!resizing) return;
		const w = Math.max(MIN_COL_W, Math.min(MAX_COL_W, resizing.w + (e.clientX - resizing.x) / z));
		if (widths.get(resizing.c) === w) return;
		widths.set(resizing.c, w);
		widthsTick++;
	}

	function resetWidth(c: number) {
		if (!widths.has(c)) return;
		widths.delete(c);
		widthsTick++;
	}

	function setSort(next: TableSortReq | null) {
		if ((next?.col ?? -1) === (sort?.col ?? -1) && next?.desc === sort?.desc) return;
		sort = next;
		saveUi();
		bump();
		if (query) void runSearch(false);
	}

	function cycleSort(c: number) {
		if (sort?.col !== c) setSort({ col: c, desc: false });
		else if (!sort.desc) setSort({ col: c, desc: true });
		else setSort(null);
	}

	function headerMenu(e: MouseEvent, c: ColVis) {
		e.preventDefault();
		const model: MenuModel = {
			header: { title: header && c.label ? c.label : `Kolom ${colName(c.c)}` },
			items: [
				{ id: 'asc', label: 'Urutkan naik', icon: ArrowUp01Icon },
				{ id: 'desc', label: 'Urutkan turun', icon: ArrowDown01Icon },
				{ id: 'none', label: 'Urutan asli', disabled: !sort }
			]
		};
		openMenu(model, menuPoint(e), (id) => {
			if (id === 'asc') setSort({ col: c.c, desc: false });
			else if (id === 'desc') setSort({ col: c.c, desc: true });
			else if (id === 'none') setSort(null);
		});
	}

	function toggleHeader() {
		header = !header;
		saveUi();
		bump();
		// Display rows shift by one record when the header toggles, so the selection is dropped.
		sel = null;
		if (query) void runSearch(false);
	}

	function pickSheet(i: number) {
		if (i === sheet && meta) return;
		sheet = i;
		sort = null;
		widths.clear();
		widthsTick++;
		sel = null;
		hits = null;
		hitSet = new Set();
		saveUi();
		if (scroller) {
			scroller.scrollTop = 0;
			scroller.scrollLeft = 0;
		}
		void open(true);
	}

	// --- copy, status, formula ------------------------------------------------------

	export function hasSelection(): boolean {
		return !!sel && !!meta;
	}

	export function copySelection(): Promise<void> {
		return copy();
	}

	async function copy() {
		if (!sel || !meta) return;
		const r = selRect(sel);
		try {
			const text = await tableCopy(root, rel, view, r.r0, r.r1 - 1, r.c0, r.c1 - 1);
			await writeText(text);
			toast(`Disalin ${fmt((r.r1 - r.r0) * (r.c1 - r.c0))} sel`);
		} catch (e) {
			toast(errorText(e));
		}
	}

	const status = $derived.by(() => {
		void cacheTick;
		if (!rect || !meta) return '';
		let a: number | null = null;
		let b: number | null = null;
		if (!sort) {
			a = rect.r0 + hdr + 1;
			b = rect.r1 - 1 + hdr + 1;
		} else if (rect.r1 - rect.r0 === 1) {
			a = b = fileRow(rect.r0);
		}
		return selStatus(meta.kind, rect, a, b);
	});

	/** `sheet:record:col` of a single selected sheet cell whose record is known, else ''. */
	const formulaAt = $derived.by(() => {
		void cacheTick;
		if (!rect || meta?.kind !== 'sheet' || rect.r1 - rect.r0 !== 1 || rect.c1 - rect.c0 !== 1) return '';
		const row = fileRow(rect.r0);
		return row === null ? '' : `${sheet}:${row - 1}:${rect.c0}`;
	});

	// Formula of a single selected sheet cell (debounced while moving).
	$effect(() => {
		formula = null;
		void reloadTick;
		if (!formulaAt) return;
		const [s, row, c] = formulaAt.split(':').map(Number);
		const g = gen;
		const t = setTimeout(() => {
			tableCell(root, rel, s, row, c).then(
				(d) => {
					if (!dead && g === gen && d.formula) formula = d.formula.startsWith('=') ? d.formula : `=${d.formula}`;
				},
				() => {}
			);
		}, 100);
		return () => clearTimeout(t);
	});

	// Sorted view: original rows of the selection, ready for a mention.
	$effect(() => {
		void reloadTick;
		if (!rect || !sort || rect.r1 - rect.r0 > MAX_REF_ROWS) return;
		const { r0, r1 } = rect;
		const v = view;
		const g = gen;
		const t = setTimeout(() => {
			tableOriginRows(root, rel, v, r0, r1 - 1).then(
				(rows) => {
					if (!dead && g === gen) origin = { gen: g, r0, r1, rows };
				},
				() => {}
			);
		}, 100);
		return () => clearTimeout(t);
	});

	// --- search ------------------------------------------------------------------

	async function openSearch() {
		searchOpen = true;
		await tick();
		searchEl?.focus();
		searchEl?.select();
	}

	function closeSearch() {
		searchOpen = false;
		query = '';
		hits = null;
		hitIdx = -1;
		hitSet = new Set();
		searchReq++;
		clearTimeout(searchTimer);
		scroller?.focus({ preventScroll: true });
	}

	function onQuery() {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => void runSearch(true), 200);
	}

	async function runSearch(jump: boolean) {
		const q = query;
		const mine = ++searchReq;
		if (!q || !meta) {
			hits = null;
			hitSet = new Set();
			hitIdx = -1;
			return;
		}
		try {
			const h = await tableSearch(root, rel, view, q);
			if (dead || mine !== searchReq) return;
			const w = colsN;
			hits = h;
			hitSet = new Set(h.hits.map(([r, c]) => r * w + c));
			hitIdx = h.hits.length ? Math.min(Math.max(hitIdx, 0), h.hits.length - 1) : -1;
			if (jump && h.hits.length) {
				hitIdx = 0;
				gotoHit(0);
			}
		} catch (e) {
			if (dead || mine !== searchReq) return;
			hits = null;
			hitSet = new Set();
			toast(errorText(e));
		}
	}

	function gotoHit(i: number) {
		const h = hits?.hits[i];
		if (!h) return;
		sel = { anchor: [h[0], h[1]], head: [h[0], h[1]] };
		reveal(h);
	}

	function searchKey(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			closeSearch();
		} else if (e.key === 'Enter') {
			e.preventDefault();
			const n = hits?.hits.length ?? 0;
			if (!n) return;
			hitIdx = (hitIdx + (e.shiftKey ? -1 : 1) + n) % n;
			gotoHit(hitIdx);
		}
	}

	// --- mention (Alt+K in the pane) -------------------------------------------------

	/** Original 1-based file rows of display rows r0..r1 (exclusive), or null when not known yet. */
	function sortedRows(r0: number, r1: number): number[] | null {
		if (origin && origin.gen === gen && origin.r0 === r0 && origin.r1 === r1) return origin.rows.map((x) => x + 1);
		const out: number[] = [];
		for (let r = r0; r < r1; r++) {
			const rec = cache.peekCurrent(`${Math.floor(r / PAGE_ROWS)}:${Math.floor((rect?.c0 ?? 0) / PAGE_COLS)}`)?.rows[r % PAGE_ROWS];
			if (rec === undefined) return null;
			out.push(rec + 1);
		}
		return out;
	}

	/**
	 * Reference + preview for the current selection; null when nothing is selected (the pane
	 * then mentions the whole file). Throws an Error carrying the toast text when refused.
	 */
	export function mentionInfo(): {
		suffix: string;
		preview: string[][];
		rowNames: string[];
		colNames: string[];
		include: () => Promise<string>;
	} | null {
		if (!sel || !meta) return null;
		const r = selRect(sel);
		const v = view;
		let suffix: string | null;
		let rowNames: string[];
		const common = { kind: meta.kind, sheet: meta.sheets[meta.sheet] ?? '', c0: r.c0, c1: r.c1 - 1, totalCols: meta.cols };
		if (!sort) {
			const a = r.r0 + hdr + 1;
			const b = r.r1 - 1 + hdr + 1;
			suffix = tableRef({ ...common, rows: [], runs: [[a, b]] });
			rowNames = Array.from({ length: Math.min(6, r.r1 - r.r0) }, (_, i) => String(a + i));
		} else {
			if (r.r1 - r.r0 > MAX_REF_ROWS) throw new Error(REFUSED);
			const rows = sortedRows(r.r0, r.r1);
			if (!rows) throw new Error('Rentang masih dimuat, coba lagi sebentar');
			suffix = tableRef({ ...common, rows });
			rowNames = rows.slice(0, 6).map(String);
		}
		if (suffix === null) throw new Error(REFUSED);
		const preview = previewCells((row, c) => pageOf(row, c)?.cells[row % PAGE_ROWS]?.[c % PAGE_COLS], r);
		const colNames = Array.from({ length: Math.min(6, r.c1 - r.c0) }, (_, i) => colName(r.c0 + i));
		return {
			suffix,
			preview,
			rowNames,
			colNames,
			include: () => tableCopy(root, rel, v, r.r0, r.r1 - 1, r.c0, r.c1 - 1)
		};
	}

	/** Viewport point just below the selection's first visible row, or null without a selection. */
	export function pointAtSelection(): { x: number; y: number } | null {
		if (!rect || !scroller) return null;
		const b = scroller.getBoundingClientRect();
		const x = b.left + (gutter + cols.x(rect.c0) - sl) * z;
		const y = b.top + (HEADER_H + rect.r0 * ROW_H + ROW_H - vTop) * z + 6;
		return {
			x: Math.max(b.left + gutter * z, Math.min(b.right - 40, x)),
			y: Math.max(b.top + HEADER_H * z, Math.min(b.bottom - 20, y))
		};
	}

	const activeId = $derived.by(() => {
		if (!sel) return undefined;
		const [r, c] = sel.head;
		return r >= win.r0 && r < win.r1 && c >= win.c0 && c < win.c1 ? `${uid}-${r}-${c}` : undefined;
	});
	const sortedLabel = (c: number) =>
		sort?.col === c ? (sort.desc ? 'descending' : 'ascending') : undefined;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tv" bind:this={host} onkeydown={rootKey}>
	<div class="toolbar">
		<label class="hdr-toggle">
			<input type="checkbox" checked={header} onchange={toggleHeader} disabled={!meta} />
			Baris pertama = header
		</label>
		{#if rawable}
			<button class="tbtn" onclick={onRaw}>Lihat mentah</button>
		{/if}
		{#if info}
			<span class="info">{info}</span>
		{/if}
		<span class="grow"></span>
		{#if searchOpen}
			<div class="search" role="search">
				<input
					bind:this={searchEl}
					bind:value={query}
					oninput={onQuery}
					onkeydown={searchKey}
					placeholder="Cari di sheet…"
					aria-label="Cari di sheet"
					spellcheck="false"
				/>
				<span class="count" aria-live="polite">{searchCounter(hitIdx, hits)}</span>
				<button class="icon icon-btn" aria-label="Tutup pencarian" title="Tutup (Esc)" onclick={closeSearch}>
					<HugeiconsIcon icon={Cancel01Icon} size={16} strokeWidth={1.8} />
				</button>
			</div>
		{/if}
	</div>

	{#if failure}
		<div class="banner err" role="alert">
			<span>{failure}</span>
			{#if rawable}
				<button class="tbtn" onclick={onRaw}>Lihat mentah</button>
			{/if}
		</div>
	{/if}
	{#if removed}
		<p class="banner warn" role="status">File dihapus dari disk</p>
	{/if}
	{#if meta?.truncated}
		<p class="banner warn" role="status">Hanya 10.000.000 baris pertama yang ditampilkan</p>
	{/if}

	<div class="body">
		{#if meta}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
			<div
				class="scroller"
				bind:this={scroller}
				role="grid"
				tabindex="0"
				aria-label={name}
				aria-rowcount={rowsN + 1}
				aria-colcount={colsN + 1}
				aria-multiselectable="true"
				aria-activedescendant={activeId}
				style:--z={z}
				onscroll={onScrollEvent}
				onkeydown={gridKey}
				onpointerdown={gridDown}
				onpointermove={gridMove}
				onpointerup={stopDrag}
				onpointercancel={stopDrag}
				onlostpointercapture={stopDrag}
			>
				<div
					class="spacer"
					role="presentation"
					style:width="{(gutter + cols.total) * z}px"
					style:height="{(HEADER_H + rs.height) * z}px"
				>
					<div class="hrow" role="row" aria-rowindex={1} style:height="{HEADER_H * z}px">
						<div
							class="corner"
							role="columnheader"
							tabindex="-1"
							aria-colindex={1}
							title="Pilih semua"
							style:width="{gutter * z}px"
						></div>
						{#each colsVis as col (col.c)}
							<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
							<div
								class="hcell"
								class:sorted={sort?.col === col.c}
								class:on={!!rect && col.c >= rect.c0 && col.c < rect.c1}
								role="columnheader"
								tabindex="-1"
								aria-colindex={col.c + 2}
								aria-sort={sortedLabel(col.c)}
								title={col.tip || undefined}
								style:left="{col.x * z}px"
								style:width="{col.w * z}px"
								oncontextmenu={(e) => headerMenu(e, col)}
							>
								<span class="hlabel">{col.label}</span>
								<button
									class="sort icon-btn"
									tabindex="-1"
									aria-label="Urutkan kolom {colName(col.c)}"
									title={sort?.col === col.c ? (sort.desc ? 'Urutkan turun' : 'Urutkan naik') : 'Urutkan naik'}
									onpointerdown={(e) => e.stopPropagation()}
									onclick={() => cycleSort(col.c)}
								>
									<HugeiconsIcon
										icon={sort?.col === col.c && sort.desc ? ArrowDown01Icon : ArrowUp01Icon}
										size={16}
										strokeWidth={1.8}
									/>
								</button>
								<!-- svelte-ignore a11y_no_static_element_interactions -->
								<div
									class="rz"
									title="Geser untuk mengubah lebar, klik ganda untuk lebar awal"
									onpointerdown={(e) => resizeDown(e, col.c)}
									onpointermove={resizeMove}
									onpointerup={resizeEnd}
									onpointercancel={resizeEnd}
									onlostpointercapture={resizeEnd}
									ondblclick={() => resetWidth(col.c)}
								></div>
							</div>
						{/each}
					</div>
					{#each rowsVis as row (row.r)}
						<div
							class="row"
							role="row"
							aria-rowindex={row.r + 2}
							style:top="{row.top * z}px"
							style:height="{ROW_H * z}px"
						>
							<div
								class="rn"
								class:on={!!rect && row.r >= rect.r0 && row.r < rect.r1}
								role="rowheader"
								aria-colindex={1}
								style:width="{gutter * z}px"
							>
								{row.num}
							</div>
							{#each colsVis as col, j (col.c)}
								{@const k = row.kinds[j]}
								{@const on = !!rect && row.r >= rect.r0 && row.r < rect.r1 && col.c >= rect.c0 && col.c < rect.c1}
								<div
									class="cell"
									class:num={k === 'n'}
									class:err={k === 'e'}
									class:on
									class:head={!!sel && sel.head[0] === row.r && sel.head[1] === col.c}
									class:hit={hitSet.size > 0 && hitSet.has(row.r * colsN + col.c)}
									id="{uid}-{row.r}-{col.c}"
									data-cell
									role="gridcell"
									aria-colindex={col.c + 2}
									aria-selected={on}
									style:left="{col.x * z}px"
									style:width="{col.w * z}px"
								>
									{row.texts[j]}
								</div>
							{/each}
						</div>
					{/each}
				</div>
			</div>
			{#if rowsN === 0 && colsN === 0 && !opening}
				<p class="empty">Tabel kosong</p>
			{/if}
		{/if}
		{#if opening}
			<div class="opening" role="status">Membuka sheet…</div>
		{/if}
	</div>

	{#if meta && meta.kind === 'sheet' && meta.sheets.length > 0}
		<div class="sheets" role="tablist" aria-label="Sheet">
			{#each meta.sheets as s, i (i)}
				<button role="tab" class="stab" class:on={i === sheet} aria-selected={i === sheet} onclick={() => pickSheet(i)}>
					{s}
				</button>
			{/each}
		</div>
	{/if}

	{#if status || formula}
		<div class="status" aria-live="polite">
			<span>{status}</span>
			{#if formula}
				<span class="formula" title={formula}>Rumus: {formula}</span>
			{/if}
		</div>
	{/if}
</div>

<style>
	.tv {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
		min-width: 0;
		font-size: calc(12px * var(--viewer-zoom, 1));
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 30px;
		padding: 0 10px;
		border-bottom: 1px solid var(--line);
		background: var(--chrome);
		color: var(--dim);
		font-size: 12px;
		flex-shrink: 0;
	}
	.hdr-toggle {
		display: flex;
		align-items: center;
		gap: 6px;
		white-space: nowrap;
		cursor: pointer;
	}
	.grow {
		flex: 1;
	}
	.info {
		white-space: nowrap;
	}
	.tbtn {
		height: 22px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 5px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.tbtn:hover,
	.tbtn:focus-visible {
		background: var(--tab-active);
	}
	.search {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.search input {
		width: 180px;
		height: 22px;
		padding: 0 6px;
		border: 1px solid var(--line);
		border-radius: 5px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
		font-size: 12px;
	}
	.search input:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.count {
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	.icon {
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		border: 0;
		border-radius: 5px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.icon:hover,
	.icon:focus-visible {
		color: var(--text);
		background: var(--tab-active);
	}
	.banner {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0;
		padding: 6px 12px;
		font-size: 12px;
		flex-shrink: 0;
	}
	.banner.warn {
		background: rgba(224, 176, 74, 0.14);
		color: var(--warn);
	}
	.banner.err {
		background: rgba(224, 96, 96, 0.14);
		color: #e08080;
	}
	.body {
		position: relative;
		flex: 1;
		min-height: 0;
		display: flex;
	}
	.scroller {
		position: relative;
		flex: 1;
		min-width: 0;
		overflow: auto;
		outline: none;
		background: var(--bg);
		color: var(--text);
		font-family: var(--mono);
		overscroll-behavior: contain;
		user-select: none;
	}
	.scroller:focus-visible .cell.head {
		outline-color: var(--working);
	}
	.spacer {
		position: relative;
	}
	.hrow {
		position: sticky;
		top: 0;
		z-index: 3;
		width: 100%;
		background: var(--chrome);
		border-bottom: 1px solid var(--line);
		box-sizing: border-box;
	}
	.corner {
		position: sticky;
		left: 0;
		z-index: 2;
		height: 100%;
		background: var(--chrome);
		border-right: 1px solid var(--line);
		box-sizing: border-box;
		cursor: pointer;
	}
	.hcell {
		position: absolute;
		top: 0;
		height: 100%;
		display: flex;
		align-items: center;
		padding: 0 2px 0 6px;
		box-sizing: border-box;
		border-right: 1px solid var(--line);
		color: var(--dim);
		font-family: var(--sans);
		cursor: default;
	}
	.hcell.on {
		color: var(--text);
		background: var(--tab-active);
	}
	.hlabel {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		text-align: center;
	}
	.sort {
		display: grid;
		place-items: center;
		width: 20px;
		height: 20px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--dim);
		cursor: pointer;
		opacity: 0;
		flex-shrink: 0;
	}
	.hcell:hover .sort,
	.hcell.sorted .sort {
		opacity: 1;
	}
	.hcell.sorted .sort {
		color: var(--working);
	}
	.sort:hover {
		background: var(--line);
		color: var(--text);
	}
	.rz {
		position: absolute;
		top: 0;
		right: -3px;
		width: 6px;
		height: 100%;
		cursor: col-resize;
		z-index: 1;
	}
	.row {
		position: absolute;
		left: 0;
		width: 100%;
	}
	.rn {
		position: sticky;
		left: 0;
		z-index: 2;
		height: 100%;
		padding: 0 6px;
		box-sizing: border-box;
		background: var(--chrome);
		border-right: 1px solid var(--line);
		border-bottom: 1px solid var(--line);
		color: var(--dim);
		text-align: right;
		line-height: calc(24px * var(--z) - 1px);
		font-variant-numeric: tabular-nums;
		cursor: default;
	}
	.rn.on {
		color: var(--text);
		background: var(--tab-active);
	}
	.cell {
		position: absolute;
		top: 0;
		height: 100%;
		padding: 0 6px;
		box-sizing: border-box;
		border-right: 1px solid var(--line);
		border-bottom: 1px solid var(--line);
		line-height: calc(24px * var(--z) - 1px);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.cell.num {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.cell.err {
		color: var(--danger);
	}
	.cell.hit {
		background: rgba(224, 176, 74, 0.2);
	}
	.cell.on {
		background: rgba(106, 168, 240, 0.16);
	}
	.cell.head {
		outline: 2px solid var(--dim);
		outline-offset: -2px;
	}
	.empty {
		position: absolute;
		inset: 40px 0 auto;
		margin: 0;
		text-align: center;
		color: var(--dim);
	}
	.opening {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		background: color-mix(in srgb, var(--bg) 70%, transparent);
		color: var(--dim);
		font-size: 12px;
		z-index: 5;
	}
	.sheets {
		display: flex;
		overflow-x: auto;
		border-top: 1px solid var(--line);
		background: var(--chrome);
		flex-shrink: 0;
	}
	.stab {
		flex-shrink: 0;
		height: 26px;
		padding: 0 12px;
		border: 0;
		border-top: 2px solid transparent;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.stab:hover,
	.stab:focus-visible {
		color: var(--text);
	}
	.stab.on {
		background: var(--bg);
		color: var(--text);
		border-top-color: var(--working);
	}
	.status {
		display: flex;
		gap: 12px;
		padding: 3px 12px;
		border-top: 1px solid var(--line);
		background: var(--chrome);
		color: var(--dim);
		font-size: 11px;
		flex-shrink: 0;
		white-space: nowrap;
		overflow: hidden;
	}
	.formula {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		font-family: var(--mono);
	}
</style>
