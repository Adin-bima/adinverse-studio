import { beforeEach, describe, expect, test, vi } from 'vitest';
import { get } from 'svelte/store';

const saved: unknown[] = [];
vi.mock('./api', () => ({
	savePersisted: vi.fn(async (p: unknown) => {
		saved.push(p);
		return null;
	}),
	setActiveSession: vi.fn(async () => null),
	detach: vi.fn(async () => null)
}));

import {
	initZoom,
	sanitizeZoom,
	stepZoom,
	termFontSize,
	ZOOM_STEPS,
	uiZoom,
	viewerZoom,
	zoomBy,
	zoomHint,
	zoomPercent,
	zoomScopeFor
} from './zoom';
import { prefs } from './stores';

describe('stepZoom', () => {
	test('walks the steps and stops at the ends', () => {
		expect(stepZoom(1, 'in')).toBe(1.1);
		expect(stepZoom(1, 'out')).toBe(0.9);
		expect(stepZoom(2, 'in')).toBe(2);
		expect(stepZoom(0.5, 'out')).toBe(0.5);
		expect(stepZoom(1.75, 'reset')).toBe(1);
	});
	test('an off-step value moves to the neighbouring step', () => {
		expect(stepZoom(1.05, 'in')).toBe(1.1);
		expect(stepZoom(1.05, 'out')).toBe(1);
		expect(stepZoom(0.51, 'out')).toBe(0.5);
	});
	test('junk and out-of-range values are clamped', () => {
		expect(sanitizeZoom(NaN)).toBe(1);
		expect(sanitizeZoom('2' as never)).toBe(1);
		expect(sanitizeZoom(9)).toBe(2);
		expect(sanitizeZoom(0.1)).toBe(0.5);
		expect(zoomPercent(1.1)).toBe(110);
		expect(zoomPercent(0.67)).toBe(67);
	});
});

describe('routing', () => {
	test('the viewer area owns zoom, the rest is global', () => {
		const el = (hit: boolean) => ({ closest: (sel: string) => (hit && sel === '[data-zoom-viewer]' ? {} : null) });
		expect(zoomScopeFor(el(true))).toBe('viewer');
		expect(zoomScopeFor(el(false))).toBe('ui');
		expect(zoomScopeFor(null)).toBe('ui');
	});
});

describe('termFontSize', () => {
	test('base zoom gives the 13.34 px / 8 px cell', () => {
		expect(termFontSize(1)).toBe(13.34);
	});
	test('every step keeps whole, monotonic cell widths', () => {
		let prev = 0;
		for (const z of ZOOM_STEPS) {
			const size = termFontSize(z);
			const cell = Math.floor(size * 0.6);
			expect(Math.abs(size * 0.6 - cell)).toBeLessThan(0.02);
			expect(cell).toBeGreaterThanOrEqual(prev);
			prev = cell;
		}
	});
});

describe('zoomBy', () => {
	beforeEach(() => {
		uiZoom.set(1);
		viewerZoom.set(1);
	});
	test('ui zoom persists and shows the hint', () => {
		zoomBy('ui', 'in');
		expect(get(uiZoom)).toBe(1.1);
		expect(get(prefs).uiZoom).toBe(1.1);
		expect(get(zoomHint)).toBe('Zoom 110%');
	});
	test('viewer zoom leaves the ui zoom alone', () => {
		zoomBy('viewer', 'out');
		expect(get(uiZoom)).toBe(1);
		expect(get(viewerZoom)).toBe(0.9);
		expect(get(prefs).viewerZoom).toBe(0.9);
		expect(get(zoomHint)).toBe('Zoom viewer 90%');
	});
	test('initZoom restores clamped values', () => {
		initZoom(9, 'x');
		expect(get(uiZoom)).toBe(2);
		expect(get(viewerZoom)).toBe(1);
	});
});
