import { describe, expect, it } from 'vitest';
import { ChromeLearner, SETTLE_MS, cropFromInsets } from './crop';
import { toPtyCoords } from './layout-origin';
import type { Rect, SessionView, TabLayout } from './types';

function layoutOf(area: Rect, rects: Rect[]): TabLayout {
	return {
		tabId: 'w1:t1',
		workspaceId: 'w1',
		area,
		panes: rects.map((rect, i) => ({ paneId: `w1:p${i + 1}`, rect, focused: i === 0 })),
		splits:
			rects.length > 1
				? [{ id: 's1', direction: 'right', ratio: 0.5, rect: area }]
				: [],
		zoomed: false
	};
}

function viewOf(protocol: number, layout: TabLayout | null): SessionView {
	return {
		name: 's',
		version: null,
		protocol,
		workspaces: [],
		tabs: [],
		panes: [],
		focusedWorkspaceId: 'w1',
		focusedTabId: 'w1:t1',
		focusedPaneId: 'w1:p1',
		layoutArea: layout?.area ?? null,
		layout
	};
}

describe('toPtyCoords', () => {
	// Measured on herdr 0.9.5 (protocol 22) in a 100x30 PTY: sidebar 26 columns
	// on the left, tab bar 1 row on top, pane area reported at 0,0.
	it('moves a herdr 0.9 layout behind the sidebar and tab bar', () => {
		const area = { x: 0, y: 0, width: 74, height: 29 };
		const v = viewOf(
			22,
			layoutOf(area, [
				{ x: 0, y: 0, width: 37, height: 29 },
				{ x: 37, y: 0, width: 37, height: 29 }
			])
		);
		const out = toPtyCoords(v, { cols: 100, rows: 30 });
		const moved = { x: 26, y: 1, width: 74, height: 29 };
		expect(out.layoutArea).toEqual(moved);
		expect(out.layout?.area).toEqual(moved);
		expect(out.layout?.panes.map((p) => p.rect)).toEqual([
			{ x: 26, y: 1, width: 37, height: 29 },
			{ x: 63, y: 1, width: 37, height: 29 }
		]);
		expect(out.layout?.splits[0].rect).toEqual(moved);
	});

	it('does not change the input view', () => {
		const v = viewOf(22, layoutOf({ x: 0, y: 0, width: 74, height: 29 }, [{ x: 0, y: 0, width: 74, height: 29 }]));
		const before = structuredClone(v);
		toPtyCoords(v, { cols: 100, rows: 30 });
		expect(v).toEqual(before);
	});

	it('keeps herdr 0.8 layouts, which are already in PTY cells', () => {
		const v = viewOf(19, layoutOf({ x: 0, y: 0, width: 74, height: 29 }, [{ x: 0, y: 0, width: 74, height: 29 }]));
		expect(toPtyCoords(v, { cols: 100, rows: 30 })).toBe(v);
	});

	it('keeps a layout that already has an offset', () => {
		const v = viewOf(22, layoutOf({ x: 26, y: 1, width: 74, height: 29 }, [{ x: 26, y: 1, width: 74, height: 29 }]));
		expect(toPtyCoords(v, { cols: 100, rows: 30 })).toBe(v);
	});

	it('keeps a layout with no chrome around it', () => {
		const v = viewOf(22, layoutOf({ x: 0, y: 0, width: 100, height: 30 }, [{ x: 0, y: 0, width: 100, height: 30 }]));
		expect(toPtyCoords(v, { cols: 100, rows: 30 })).toBe(v);
	});

	it('keeps a layout larger than the PTY (laid out for another client)', () => {
		const v = viewOf(22, layoutOf({ x: 0, y: 0, width: 120, height: 29 }, [{ x: 0, y: 0, width: 120, height: 29 }]));
		expect(toPtyCoords(v, { cols: 100, rows: 30 })).toBe(v);
	});

	it('keeps a view without a PTY size or a layout', () => {
		const v = viewOf(22, layoutOf({ x: 0, y: 0, width: 74, height: 29 }, [{ x: 0, y: 0, width: 74, height: 29 }]));
		expect(toPtyCoords(v, null)).toBe(v);
		const empty = viewOf(22, null);
		expect(toPtyCoords(empty, { cols: 100, rows: 30 })).toBe(empty);
	});

	it('lets the chrome learner crop the herdr 0.9 sidebar on the left', () => {
		const pty = { cols: 100, rows: 30 };
		const v = toPtyCoords(
			viewOf(22, layoutOf({ x: 0, y: 0, width: 74, height: 29 }, [{ x: 0, y: 0, width: 74, height: 29 }])),
			pty
		);
		const learner = new ChromeLearner();
		expect(learner.observe(v.layoutArea, pty, pty, 0, SETTLE_MS + 1)).toBe('changed');
		expect(learner.insets).toEqual({ left: 26, top: 1, right: 0, bottom: 0 });
		expect(cropFromInsets(learner.insets, 74, 29)).toEqual({
			left: 26,
			top: 1,
			right: 0,
			bottom: 0,
			ptyCols: 100,
			ptyRows: 30
		});
	});
});
