import type { Crop } from './crop';
import type { LayoutSplit, Rect, TabLayout } from './types';

/** Pixel relative to `.host` to a 0-based PTY cell (crop offset included). */
export function cellAt(
	px: number,
	py: number,
	cell: { w: number; h: number },
	crop: Crop
): { col: number; row: number } {
	return {
		col: Math.floor(px / cell.w) + crop.left,
		row: Math.floor(py / cell.h) + crop.top
	};
}

function inside(r: Rect, col: number, row: number): boolean {
	return col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height;
}

/** Pane whose rect holds the cell; borders and outside give null. */
export function paneAt(layout: TabLayout, col: number, row: number): string | null {
	for (const p of layout.panes) if (inside(p.rect, col, row)) return p.paneId;
	return null;
}

function contains(outer: Rect, r: Rect): boolean {
	return (
		r.x >= outer.x &&
		r.y >= outer.y &&
		r.x + r.width <= outer.x + outer.width &&
		r.y + r.height <= outer.y + outer.height
	);
}

function firstSize(total: number, ratio: number): number {
	return Math.floor(total * ratio + 0.5);
}

/**
 * Recomputes pane rects against another area, from the split ratios. The
 * first child gets round-half-up(size * ratio) cells, the second child the
 * rest, with no gap between them (measured in the P2 spike at ratio 0.5).
 */
export function relayout(layout: TabLayout, area: Rect): TabLayout {
	const rects = new Map<string, Rect>();
	const used = new Set<string>();

	const walk = (ids: string[], old: Rect, now: Rect): void => {
		if (ids.length === 0) return;
		const members = layout.panes.filter((p) => ids.includes(p.paneId));
		let split: LayoutSplit | undefined;
		for (const s of layout.splits) {
			if (used.has(s.id) || !members.every((p) => contains(s.rect, p.rect))) continue;
			if (!split || s.rect.width * s.rect.height < split.rect.width * split.rect.height) split = s;
		}
		if (ids.length === 1 || !split) {
			rects.set(ids[0], now);
			return;
		}
		used.add(split.id);
		const horizontal = split.direction === 'right';
		const oldTotal = horizontal ? split.rect.width : split.rect.height;
		const oldStart = horizontal ? split.rect.x : split.rect.y;
		const boundary = oldStart + firstSize(oldTotal, split.ratio);
		const first = members.filter((p) => (horizontal ? p.rect.x : p.rect.y) < boundary);
		const second = members.filter((p) => (horizontal ? p.rect.x : p.rect.y) >= boundary);
		const nowTotal = horizontal ? now.width : now.height;
		const nowStart = horizontal ? now.x : now.y;
		const a = firstSize(nowTotal, split.ratio);
		const bStart = nowStart + a;
		const bSize = nowTotal - a;
		const rectA: Rect = horizontal ? { ...now, width: a } : { ...now, height: a };
		const rectB: Rect = horizontal
			? { ...now, x: bStart, width: bSize }
			: { ...now, y: bStart, height: bSize };
		walk(first.map((p) => p.paneId), old, rectA);
		walk(second.map((p) => p.paneId), old, rectB);
	};

	walk(layout.panes.map((p) => p.paneId), layout.area, area);
	return {
		...layout,
		area,
		panes: layout.panes.map((p) => ({ ...p, rect: rects.get(p.paneId) ?? p.rect }))
	};
}

export type MouseMods = { shift?: boolean; alt?: boolean; ctrl?: boolean };

/**
 * SGR right-click press + release at a 0-based PTY cell (sequence is 1-based).
 * Modifiers add to the button code: Shift 4, Alt/Meta 8, Ctrl 16.
 */
export function sgrRightClick(col: number, row: number, mods: MouseMods = {}): string {
	const b = 2 + (mods.shift ? 4 : 0) + (mods.alt ? 8 : 0) + (mods.ctrl ? 16 : 0);
	const at = `${col + 1};${row + 1}`;
	return `\x1b[<${b};${at}M\x1b[<${b};${at}m`;
}

/**
 * True when the layout belongs to our PTY: its area, shifted by the learned
 * insets, spans exactly the PTY grid. False means a foreign client owns the
 * layout and the caller should fall back to the focused pane.
 */
export function layoutMatchesPty(
	layout: TabLayout,
	pty: { cols: number; rows: number },
	insets: { left: number; top: number; right: number; bottom: number }
): boolean {
	const a = layout.area;
	return (
		a.x === insets.left &&
		a.y === insets.top &&
		a.x + a.width + insets.right === pty.cols &&
		a.y + a.height + insets.bottom === pty.rows
	);
}

/** A pane rect in cells to CSS px relative to `.host` (the crop shifts it up and left). */
export function rectToPx(
	r: Rect,
	cell: { w: number; h: number },
	crop: Crop
): { left: number; top: number; width: number; height: number } {
	return {
		left: (r.x - crop.left) * cell.w,
		top: (r.y - crop.top) * cell.h,
		width: r.width * cell.w,
		height: r.height * cell.h
	};
}

/** The pane area of our PTY grid: the grid without the cropped chrome. */
function ownArea(crop: Crop): Rect {
	return {
		x: crop.left,
		y: crop.top,
		width: crop.ptyCols - crop.left - crop.right,
		height: crop.ptyRows - crop.top - crop.bottom
	};
}

function ownsLayout(layout: TabLayout, crop: Crop): boolean {
	return layoutMatchesPty(layout, { cols: crop.ptyCols, rows: crop.ptyRows }, crop);
}

/**
 * Target of a right-click at a pixel relative to `.host`. `col`/`row` is the
 * PTY cell (crop included). When the layout is ours, the pane under the cell
 * (null on a border or the chrome); when another client owns the layout,
 * its rects say nothing about our screen, so the focused pane.
 */
export function hitPane(
	layout: TabLayout | null,
	focusedPaneId: string | null,
	px: number,
	py: number,
	cell: { w: number; h: number },
	crop: Crop
): { paneId: string | null; col: number; row: number } {
	const { col, row } = cellAt(px, py, cell, crop);
	return { paneId: paneAtCell(layout, focusedPaneId, col, row, crop).paneId, col, row };
}

/**
 * Pane under a PTY cell. `exact` only when the layout is ours and the cell is
 * inside a pane; otherwise the focused pane stands in (`exact: false`), or
 * null on a border or the chrome of our own layout.
 */
export function paneAtCell(
	layout: TabLayout | null,
	focusedPaneId: string | null,
	col: number,
	row: number,
	crop: Crop
): { paneId: string | null; exact: boolean } {
	if (!layout || !ownsLayout(layout, crop)) return { paneId: focusedPaneId, exact: false };
	const paneId = paneAt(layout, col, row);
	return { paneId, exact: paneId !== null };
}

/**
 * Where a pane sits on our screen in cells: its rect when the layout is ours,
 * else recomputed from the split ratios against our pane area.
 */
export function paneRect(layout: TabLayout | null, paneId: string, crop: Crop): Rect | null {
	if (!layout) return null;
	const own = ownsLayout(layout, crop) ? layout : relayout(layout, ownArea(crop));
	return own.panes.find((p) => p.paneId === paneId)?.rect ?? null;
}

/** A PTY cell as a 1-based position inside `rect`, as the pane's program counts it. */
export function paneRelative(
	cell: { col: number; row: number },
	rect: Rect
): { col: number; row: number } {
	return { col: cell.col - rect.x + 1, row: cell.row - rect.y + 1 };
}

/**
 * Shift+right-click passthrough: herdr 0.8 keeps right clicks for its own
 * menu, so the click goes straight to the pane's program (`pane.send_text`)
 * as an SGR right press + release at the pane-relative cell. 'foreign' when
 * another client owns the layout (no reliable rect); null off any pane.
 */
export function passthroughClick(
	layout: TabLayout | null,
	crop: Crop,
	col: number,
	row: number
): { paneId: string; text: string } | 'foreign' | null {
	if (!layout || !ownsLayout(layout, crop)) return 'foreign';
	const pane = layout.panes.find((p) => inside(p.rect, col, row));
	if (!pane) return null;
	const at = paneRelative({ col, row }, pane.rect);
	// sgrRightClick takes 0-based cells.
	return { paneId: pane.paneId, text: sgrRightClick(at.col - 1, at.row - 1) };
}
