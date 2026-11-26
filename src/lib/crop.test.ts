import { describe, expect, it } from 'vitest';
import {
	ChromeLearner,
	FREEZE_MS,
	cropFor,
	cropFromInsets,
	insetsOf,
	type Insets,
	type Size
} from './crop';

describe('cropFor', () => {
	it('crops the TUI chrome around the pane area', () => {
		expect(cropFor({ x: 36, y: 1, width: 281, height: 70 }, 317, 72, 200, 60)).toEqual({
			left: 36,
			top: 1,
			right: 0,
			bottom: 1,
			ptyCols: 236,
			ptyRows: 62
		});
	});

	it('does not crop before the first layout area', () => {
		expect(cropFor(null, 120, 40, 100, 30)).toEqual({
			left: 0,
			top: 0,
			right: 0,
			bottom: 0,
			ptyCols: 100,
			ptyRows: 30
		});
	});

	it('clamps an area that sticks out of the PTY', () => {
		expect(cropFor({ x: 2, y: 0, width: 200, height: 50 }, 100, 40, 80, 30)).toEqual({
			left: 2,
			top: 0,
			right: 0,
			bottom: 0,
			ptyCols: 82,
			ptyRows: 30
		});
	});

	it('keeps chrome offsets from the size the layout describes when the visible area changes', () => {
		// Layout was computed for 236x62; the window then shrank to 150x40 cells.
		expect(cropFor({ x: 36, y: 1, width: 200, height: 60 }, 236, 62, 150, 40)).toEqual({
			left: 36,
			top: 1,
			right: 0,
			bottom: 1,
			ptyCols: 186,
			ptyRows: 42
		});
	});
});

/** herdr with fixed chrome: what it lays out for a PTY of `cols` x `rows`. */
function herdrArea(cols: number, rows: number) {
	// Fixture chrome: 36-col sidebar, 1-row tab bar, 1-row status line.
	return { x: 36, y: 1, width: cols - 36, height: rows - 2 };
}

describe('visible window', () => {
	it('shows the last pane row for the fixture layout', () => {
		const area = { x: 36, y: 1, width: 281, height: 70 };
		const c = cropFor(area, 317, 72, 281, 70);
		expect(c.ptyRows).toBe(72);
		// Visible rows are [top, top + visibleRows): 1..70.
		expect(c.top).toBe(area.y);
		expect(c.top + 70 - 1).toBe(area.y + area.height - 1);
	});

	it.each([
		[200, 60],
		[120, 30],
		[281, 70],
		[90, 24]
	])('after relayout the pane ends on the last visible row (%i x %i)', (cols, rows) => {
		const first = cropFor(herdrArea(317, 72), 317, 72, cols, rows);
		const area = herdrArea(first.ptyCols, first.ptyRows);
		const again = cropFor(area, first.ptyCols, first.ptyRows, cols, rows);
		expect(again).toEqual(first);
		expect(area.y).toBe(first.top);
		expect(area.y + area.height).toBe(first.top + rows);
		expect(area.x + area.width).toBe(first.left + cols);
	});
});

/**
 * Simulates the GUI <-> herdr loop. herdr lays out with fixed chrome for the
 * PTY size, but its view lags: a view emitted right after a resize may still
 * carry the area of the previous size.
 */
function simulate(chrome: Insets, visibles: Size[], learner = new ChromeLearner()) {
	const layout = (s: Size) => ({
		x: chrome.left,
		y: chrome.top,
		width: s.cols - chrome.left - chrome.right,
		height: s.rows - chrome.top - chrome.bottom
	});
	let now = 0;
	// Attach: the PTY starts at the visible size, uncropped.
	let pty: Size = visibles[0];
	let sent: Size = pty;
	let sentAt = 0;
	let area = layout(pty);
	const sends: Size[] = [];
	const step = (visible: Size) => {
		const c = cropFromInsets(learner.insets, visible.cols, visible.rows);
		if (c.ptyCols !== sent.cols || c.ptyRows !== sent.rows) {
			const prevArea = area;
			sent = pty = { cols: c.ptyCols, rows: c.ptyRows };
			sentAt = now;
			sends.push(sent);
			// Stale view: new PTY size, area of the old one.
			learner.observe(prevArea, pty, sent, sentAt, now + 10);
			area = layout(pty);
		}
		now += 50;
		learner.observe(area, pty, sent, sentAt, now);
	};
	for (const v of visibles) {
		for (let t = 0; t < 20; t++) step(v);
	}
	return { learner, sends, pty, area: area, now };
}

describe('ChromeLearner', () => {
	const chrome = { left: 36, top: 1, right: 0, bottom: 1 };

	it('converges through a drag A -> B -> C -> B without a resize loop', () => {
		const A = { cols: 200, rows: 60 };
		const B = { cols: 180, rows: 50 };
		const C = { cols: 160, rows: 44 };
		const r = simulate(chrome, [A, B, C, B]);
		expect(r.learner.insets).toEqual(chrome);
		// One send for learning, then one per visible size change.
		expect(r.sends).toEqual([
			{ cols: 236, rows: 62 },
			{ cols: 216, rows: 52 },
			{ cols: 196, rows: 46 },
			{ cols: 216, rows: 52 }
		]);
		// The pane's last row is the last visible row.
		const c = cropFromInsets(r.learner.insets, B.cols, B.rows);
		expect(r.area.y).toBe(c.top);
		expect(r.area.y + r.area.height).toBe(c.top + B.rows);
		expect(r.area.x + r.area.width).toBe(c.left + B.cols);
	});

	it('ignores a foreign-sized area right after attach', () => {
		const l = new ChromeLearner();
		const sent = { cols: 100, rows: 30 };
		// Another client owns the size: a larger grid, then a smaller one.
		const big = { x: 36, y: 1, width: 281, height: 70 };
		const small = { x: 10, y: 1, width: 40, height: 10 };
		expect(l.observe(small, sent, sent, 0, 50)).toBe(250);
		expect(l.observe(big, sent, sent, 0, 400)).toBe('same');
		expect(l.insets).toBeNull();
		expect(l.observe({ x: 36, y: 1, width: 64, height: 28 }, sent, sent, 0, 400)).toBe('changed');
		expect(l.insets).toEqual({ left: 36, top: 1, right: 0, bottom: 1 });
	});

	it('ignores a view whose PTY size is not the last one sent', () => {
		const l = new ChromeLearner();
		const area = { x: 36, y: 1, width: 64, height: 28 };
		expect(l.observe(area, { cols: 100, rows: 30 }, { cols: 120, rows: 30 }, 0, 1000)).toBe('same');
		expect(l.insets).toBeNull();
	});

	it('re-learns when the chrome changes (tab bar hidden: top 1 -> 0)', () => {
		const l = new ChromeLearner();
		const size = { cols: 100, rows: 30 };
		l.observe({ x: 36, y: 1, width: 64, height: 28 }, size, size, 0, 400);
		expect(l.insets).toEqual({ left: 36, top: 1, right: 0, bottom: 1 });
		expect(l.observe({ x: 36, y: 1, width: 64, height: 28 }, size, size, 0, 500)).toBe('same');
		expect(l.observe({ x: 36, y: 0, width: 64, height: 29 }, size, size, 0, 600)).toBe('changed');
		expect(l.insets).toEqual({ left: 36, top: 0, right: 0, bottom: 1 });
	});

	it('rejects negative insets', () => {
		expect(insetsOf({ x: 0, y: 0, width: 120, height: 20 }, 100, 30)).toBeNull();
		expect(cropFromInsets(null, 80, 24)).toEqual({
			left: 0,
			top: 0,
			right: 0,
			bottom: 0,
			ptyCols: 80,
			ptyRows: 24
		});
	});
});

describe('ChromeLearner with a smaller foreign client', () => {
	const visible = { cols: 200, rows: 60 };
	const ours = { left: 36, top: 1, right: 0, bottom: 1 };

	function learned() {
		const l = new ChromeLearner();
		const pty = cropFromInsets(ours, visible.cols, visible.rows);
		const size = { cols: pty.ptyCols, rows: pty.ptyRows };
		l.observe({ x: 36, y: 1, width: 200, height: 60 }, size, size, 0, 400, visible);
		expect(l.insets).toEqual(ours);
		return l;
	}

	it('rejects a settled area from a much smaller grid (cap), so the PTY does not grow', () => {
		const l = learned();
		const size = { cols: 236, rows: 62 };
		// The TUI client in a 120x40 terminal owns the layout.
		expect(l.observe({ x: 36, y: 1, width: 84, height: 38 }, size, size, 0, 800, visible)).toBe('same');
		expect(l.insets).toEqual(ours);
		expect(cropFromInsets(l.insets, visible.cols, visible.rows).ptyRows).toBe(62);
	});

	it('repeated foreign views one row short do not run away', () => {
		const l = learned();
		let now = 400;
		let size = { cols: 236, rows: 62 };
		const sizes = [size.rows];
		// The foreign layout keeps the pane one row shorter than ours.
		for (let i = 0; i < 20; i++) {
			now += 350;
			const area = { x: 36, y: 1, width: 200, height: 59 };
			if (l.observe(area, size, size, now - 350, now, visible) === 'changed') {
				const c = cropFromInsets(l.insets, visible.cols, visible.rows);
				size = { cols: c.ptyCols, rows: c.ptyRows };
				sizes.push(size.rows);
			}
		}
		// One growth, then learning freezes for FREEZE_MS; after that the cap
		// (bottom <= 3) bounds it: at most 2 rows over the real chrome, ever.
		expect(sizes.slice(0, 2)).toEqual([62, 63]);
		expect(Math.max(...sizes)).toBeLessThanOrEqual(64);
		expect(sizes.length).toBeLessThanOrEqual(3);
	});

	it('learns again after the freeze when the visible size changes or time passes', () => {
		const l = learned();
		const size = { cols: 236, rows: 62 };
		l.observe({ x: 36, y: 1, width: 200, height: 59 }, size, size, 0, 800, visible); // bottom 2
		const size2 = { cols: 236, rows: 63 };
		expect(l.observe({ x: 36, y: 1, width: 200, height: 59 }, size2, size2, 0, 1200, visible)).toBe(
			'same'
		); // bottom 3 would grow again: frozen
		const back = { x: 36, y: 1, width: 200, height: 61 }; // bottom 1 again
		expect(l.observe(back, size2, size2, 0, 1300, visible)).toBe('same');
		expect(l.observe(back, size2, size2, 0, 1300, { cols: 200, rows: 61 })).toBe('changed');
		const l2 = learned();
		l2.observe({ x: 36, y: 1, width: 200, height: 59 }, size, size, 0, 800, visible);
		l2.observe({ x: 36, y: 1, width: 200, height: 59 }, size2, size2, 0, 1200, visible);
		expect(l2.observe(back, size2, size2, 0, 1200 + FREEZE_MS, visible)).toBe('changed');
	});
});
