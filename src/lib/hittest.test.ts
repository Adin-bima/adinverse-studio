import { describe, expect, it, test } from 'vitest';
import type { Crop } from './crop';
import {
	cellAt,
	hitPane,
	paneAtCell,
	layoutMatchesPty,
	paneAt,
	paneRect,
	paneRelative,
	passthroughClick,
	rectToPx,
	relayout,
	sgrRightClick
} from './hittest';
import type { TabLayout } from './types';

const L: TabLayout = {
	tabId: 't',
	workspaceId: 'w',
	zoomed: false,
	area: { x: 36, y: 1, width: 101, height: 40 },
	panes: [
		{ paneId: 'a', focused: true, rect: { x: 36, y: 1, width: 51, height: 40 } },
		{ paneId: 'b', focused: false, rect: { x: 87, y: 1, width: 50, height: 40 } }
	],
	splits: [
		{ id: 's', direction: 'right', ratio: 0.5, rect: { x: 36, y: 1, width: 101, height: 40 } }
	]
};

describe('hittest', () => {
	it('pixel to pane through the crop', () => {
		const crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
		const c = cellAt(10 * 8 + 3, 5 * 17 + 2, { w: 8, h: 17 }, crop);
		expect(c).toEqual({ col: 46, row: 6 });
		expect(paneAt(L, c.col, c.row)).toBe('a');
		expect(paneAt(L, 86, 6)).toBe('a');
		expect(paneAt(L, 87, 6)).toBe('b');
		expect(paneAt(L, 137, 6)).toBeNull();
		expect(paneAt(L, 46, 41)).toBeNull();
	});

	it('relayout splits area by ratio', () => {
		const r = relayout(L, { x: 0, y: 0, width: 201, height: 60 });
		expect(r.panes.map((p) => p.rect.width)).toEqual([101, 100]);
		expect(r.panes[1].rect.x).toBe(101);
		expect(r.panes.every((p) => p.rect.height === 60)).toBe(true);
		expect(r.area).toEqual({ x: 0, y: 0, width: 201, height: 60 });
	});

	it('relayout handles nested down split', () => {
		const N: TabLayout = {
			...L,
			panes: [
				L.panes[0],
				{ paneId: 'b', focused: false, rect: { x: 87, y: 1, width: 50, height: 20 } },
				{ paneId: 'c', focused: false, rect: { x: 87, y: 21, width: 50, height: 20 } }
			],
			splits: [
				L.splits[0],
				{ id: 's2', direction: 'down', ratio: 0.5, rect: { x: 87, y: 1, width: 50, height: 40 } }
			]
		};
		const r = relayout(N, { x: 0, y: 0, width: 201, height: 61 });
		expect(r.panes[1].rect).toEqual({ x: 101, y: 0, width: 100, height: 31 });
		expect(r.panes[2].rect).toEqual({ x: 101, y: 31, width: 100, height: 30 });
	});

	it('layoutMatchesPty compares area plus insets with the PTY grid', () => {
		const ins = { left: 36, top: 1, right: 0, bottom: 1 };
		expect(layoutMatchesPty(L, { cols: 137, rows: 42 }, ins)).toBe(true);
		expect(layoutMatchesPty(L, { cols: 200, rows: 60 }, ins)).toBe(false);
		expect(layoutMatchesPty(L, { cols: 137, rows: 42 }, { ...ins, left: 26 })).toBe(false);
	});

	it('sgr right click is 1-based press and release', () => {
		expect(sgrRightClick(46, 6)).toBe('\x1b[<2;47;7M\x1b[<2;47;7m');
		expect(sgrRightClick(46, 6, { shift: true })).toBe('\x1b[<6;47;7M\x1b[<6;47;7m');
		expect(sgrRightClick(0, 0, { alt: true, ctrl: true })).toBe('\x1b[<26;1;1M\x1b[<26;1;1m');
	});

	it('hit-test uses our layout, else the focused pane', () => {
		const crop: Crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
		const cell = { w: 8, h: 17 };
		// Cell (88, 6): pane b.
		expect(hitPane(L, 'a', 52 * 8, 5 * 17, cell, crop)).toEqual({ paneId: 'b', col: 88, row: 6 });
		// Below the area (row 41): the status line, no pane.
		expect(hitPane(L, 'a', 8, 40 * 17, cell, crop).paneId).toBeNull();
		// Another client owns the layout: the focused pane wherever the click is.
		const foreign: Crop = { ...crop, ptyCols: 200, ptyRows: 60 };
		expect(hitPane(L, 'a', 52 * 8, 5 * 17, cell, foreign).paneId).toBe('a');
		expect(hitPane(null, 'a', 0, 0, cell, crop).paneId).toBe('a');
	});

	it('paneAtCell says whether the pane is known or a stand-in', () => {
		const crop: Crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
		expect(paneAtCell(L, 'a', 88, 6, crop)).toEqual({ paneId: 'b', exact: true });
		expect(paneAtCell(L, 'a', 37, 41, crop)).toEqual({ paneId: null, exact: false });
		const foreign: Crop = { ...crop, ptyCols: 200, ptyRows: 60 };
		expect(paneAtCell(L, 'a', 88, 6, foreign)).toEqual({ paneId: 'a', exact: false });
		expect(paneAtCell(null, null, 0, 0, crop)).toEqual({ paneId: null, exact: false });
	});

	it('pane rect is recomputed for our grid when another client owns the layout', () => {
		const crop: Crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
		expect(paneRect(L, 'b', crop)).toEqual({ x: 87, y: 1, width: 50, height: 40 });
		const big: Crop = { ...crop, ptyCols: 237, ptyRows: 62 };
		expect(paneRect(L, 'b', big)).toEqual({ x: 137, y: 1, width: 100, height: 60 });
		expect(paneRect(L, 'x', crop)).toBeNull();
		expect(paneRect(null, 'a', crop)).toBeNull();
	});
});

test('pane-relative cell is 1-based inside the rect', () => {
	expect(paneRelative({ col: 88, row: 6 }, { x: 87, y: 1, width: 50, height: 40 })).toEqual({
		col: 2,
		row: 6
	});
	expect(paneRelative({ col: 36, row: 1 }, { x: 36, y: 1, width: 51, height: 40 })).toEqual({
		col: 1,
		row: 1
	});
});

test('shift passthrough targets the pane under the cell with pane coordinates', () => {
	const crop: Crop = { left: 36, top: 1, right: 0, bottom: 1, ptyCols: 137, ptyRows: 42 };
	expect(passthroughClick(L, crop, 88, 6)).toEqual({
		paneId: 'b',
		text: '\x1b[<2;2;6M\x1b[<2;2;6m'
	});
	expect(passthroughClick(L, crop, 10, 41)).toBeNull();
	expect(passthroughClick(L, { ...crop, ptyCols: 200 }, 88, 6)).toBe('foreign');
	expect(passthroughClick(null, crop, 88, 6)).toBe('foreign');
});

test('pane rect to popover position subtracts crop', () => {
	expect(
		rectToPx({ x: 87, y: 1, width: 50, height: 40 }, { w: 8, h: 17 }, { left: 36, top: 1 } as Crop)
	).toEqual({ left: 408, top: 0, width: 400, height: 680 });
});
