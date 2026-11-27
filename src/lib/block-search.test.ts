import { expect, test } from 'vitest';
import { blockAt, contentHeight, firstEndingBelow, firstLineOffset, lastAtMost } from './block-search';

const rects = [
	{ top: 0, bottom: 10 },
	{ top: 20, bottom: 30 },
	{ top: 30, bottom: 50 },
	{ top: 60, bottom: 70 }
];

test('firstEndingBelow finds the first block whose bottom is below y', () => {
	const bottom = (i: number) => rects[i].bottom;
	expect(firstEndingBelow(4, bottom, -5)).toBe(0);
	expect(firstEndingBelow(4, bottom, 10)).toBe(1);
	expect(firstEndingBelow(4, bottom, 35)).toBe(2);
	expect(firstEndingBelow(4, bottom, 70)).toBe(4);
});

test('blockAt returns the block under y or -1 in a gap', () => {
	const rect = (i: number) => rects[i];
	expect(blockAt(4, rect, 5)).toBe(0);
	expect(blockAt(4, rect, 15)).toBe(-1);
	expect(blockAt(4, rect, 30)).toBe(2);
	expect(blockAt(4, rect, 65)).toBe(3);
	expect(blockAt(4, rect, 80)).toBe(-1);
	expect(blockAt(0, rect, 5)).toBe(-1);
});

test('lastAtMost finds the last block starting at or before a line', () => {
	const starts = [1, 4, 9, 20];
	const v = (i: number) => starts[i];
	expect(lastAtMost(4, v, 0)).toBe(-1);
	expect(lastAtMost(4, v, 1)).toBe(0);
	expect(lastAtMost(4, v, 8)).toBe(1);
	expect(lastAtMost(4, v, 100)).toBe(3);
});

test('mention button is centred on the first line of the block', () => {
	const s = { paddingTop: '0px', borderTopWidth: '0px', lineHeight: '22.4px', fontSize: '14px' };
	expect(firstLineOffset(s, 24)).toBeCloseTo(-0.8);
	expect(firstLineOffset({ ...s, paddingTop: '10px', lineHeight: '30px' }, 24)).toBe(13);
	expect(firstLineOffset({ ...s, lineHeight: 'normal', fontSize: '20px' }, 24)).toBe(0);
	expect(firstLineOffset({ ...s, borderTopWidth: '1px', lineHeight: '40px' }, 24)).toBe(9);
});

const zero = { paddingTop: '0px', paddingBottom: '0px', borderTopWidth: '0px', borderBottomWidth: '0px' };

test('contentHeight takes padding and border off the border-box height', () => {
	expect(contentHeight(100, zero)).toBe(100);
	expect(contentHeight(100, { paddingTop: '10px', paddingBottom: '12px', borderTopWidth: '1px', borderBottomWidth: '2px' })).toBe(75);
});

test('contentHeight is never negative and ignores unparsable widths', () => {
	expect(contentHeight(4, { ...zero, paddingTop: '10px' })).toBe(0);
	expect(contentHeight(20, { ...zero, borderTopWidth: 'medium' })).toBe(20);
});
