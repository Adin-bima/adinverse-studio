import { expect, test } from 'vitest';
import { gutterSelect, lineRange, textSelectionToLines } from './selection';

test('lineRange orders ascending', () => {
	expect(lineRange(5, 3)).toEqual([3, 5]);
	expect(lineRange(3, 5)).toEqual([3, 5]);
});

test('gutter click and shift-extend', () => {
	expect(gutterSelect(null, 42, false)).toEqual([42, 42]);
	expect(gutterSelect([42, 42], 46, true)).toEqual([42, 46]);
	expect(gutterSelect([42, 46], 40, true)).toEqual([40, 42]);
	expect(gutterSelect(null, 7, true)).toEqual([7, 7]);
	expect(gutterSelect([42, 46], 50, false)).toEqual([50, 50]);
});

test('selection ending at column 0 excludes that line', () => {
	expect(textSelectionToLines(10, 13, 0)).toEqual([10, 12]);
	expect(textSelectionToLines(10, 13, 4)).toEqual([10, 13]);
	expect(textSelectionToLines(10, 10, 0)).toEqual([10, 10]);
});

import { mentionRange } from './selection';
test('stale gutter range is ignored in rendered markdown', () => {
  expect(mentionRange(true, null, [3, 5])).toBeNull();
  expect(mentionRange(true, [1, 2], [3, 5])).toEqual([1, 2]);
  expect(mentionRange(false, null, [3, 5])).toEqual([3, 5]);
  expect(mentionRange(false, null, null)).toBeNull();
});
