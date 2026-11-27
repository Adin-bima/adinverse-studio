import { describe, expect, test } from 'vitest';
import { dragDelta, toLayout, toViewportRect } from './uiscale';

const box = { left: 10, top: 20, right: 110, bottom: 60, width: 100, height: 40 };

describe('ui scale math', () => {
	test('drag deltas shrink by the zoom', () => {
		expect(dragDelta(30, 1.5)).toBe(20);
		expect(dragDelta(30, 1)).toBe(30);
		expect(dragDelta(30, 0)).toBe(30);
		expect(dragDelta(30, NaN)).toBe(30);
	});
	test('layout px for a viewport position', () => {
		expect(toLayout(300, 1.25)).toBe(240);
		expect(toLayout(300, 1)).toBe(300);
	});
	test('viewport-mode rects pass through', () => {
		expect(toViewportRect(box, 2, 'viewport')).toEqual(box);
	});
	test('layout-mode rects are scaled up', () => {
		expect(toViewportRect(box, 2, 'layout')).toEqual({ left: 20, top: 40, right: 220, bottom: 120, width: 200, height: 80 });
	});
	test('place then measure round-trips', () => {
		// Wanting a panel at viewport x=300 under zoom 1.25: set left = 240, which paints at 300.
		const z = 1.25;
		expect(toLayout(300, z) * z).toBeCloseTo(300);
	});
});
