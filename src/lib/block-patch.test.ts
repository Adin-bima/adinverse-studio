import { expect, test } from 'vitest';
import { planPatch } from './block-patch';

test('unchanged keys keep every block', () => {
	expect(planPatch(['a', 'b', 'c'], ['a', 'b', 'c'])).toEqual([0, 1, 2]);
});

test('an edit in the middle replaces only that block', () => {
	expect(planPatch(['a', 'b', 'c', 'd'], ['a', 'B', 'c', 'd'])).toEqual([0, -1, 2, 3]);
});

test('insert and delete keep the blocks around them', () => {
	expect(planPatch(['a', 'b', 'c'], ['a', 'x', 'b', 'c'])).toEqual([0, -1, 1, 2]);
	expect(planPatch(['a', 'b', 'c'], ['a', 'c'])).toEqual([0, 2]);
	expect(planPatch([], ['a'])).toEqual([-1]);
	expect(planPatch(['a'], [])).toEqual([]);
});

test('moved and repeated blocks reuse each old block at most once', () => {
	expect(planPatch(['a', 'b', 'c', 'd'], ['a', 'c', 'b', 'd'])).toEqual([0, 2, 1, 3]);
	const p = planPatch(['h', 'h', 'x'], ['h', 'y', 'h', 'h']);
	expect(p[0]).toBe(0);
	expect(p.filter((i) => i >= 0).sort()).toEqual([0, 1]);
	expect(new Set(p.filter((i) => i >= 0)).size).toBe(p.filter((i) => i >= 0).length);
});
