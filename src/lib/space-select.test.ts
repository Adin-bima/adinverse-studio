import { describe, expect, test } from 'vitest';
import {
	NO_SELECTION,
	clickMode,
	extendSelect,
	isSelected,
	pruneSelection,
	rangeSelect,
	selectedIn,
	selectedLabel,
	toggleSelect
} from './space-select';

const order = ['a', 'b', 'c', 'd', 'e'];
const none = { ctrlKey: false, metaKey: false, shiftKey: false };

describe('clickMode', () => {
	test('plain click clears, Ctrl toggles, Shift takes a range', () => {
		expect(clickMode(none, false)).toBe('plain');
		expect(clickMode({ ...none, ctrlKey: true }, false)).toBe('toggle');
		expect(clickMode({ ...none, shiftKey: true }, false)).toBe('range');
	});
	test('macOS uses Cmd, not Ctrl', () => {
		expect(clickMode({ ...none, metaKey: true }, true)).toBe('toggle');
		expect(clickMode({ ...none, ctrlKey: true }, true)).toBe('plain');
		expect(clickMode({ ...none, metaKey: true }, false)).toBe('plain');
	});
});

describe('toggleSelect', () => {
	test('adds and removes; empty gives no selection', () => {
		let s = toggleSelect(NO_SELECTION, 'g', 'b');
		expect(s).toEqual({ group: 'g', ids: ['b'], anchor: 'b', cursor: 'b' });
		s = toggleSelect(s, 'g', 'd');
		expect(s.ids).toEqual(['b', 'd']);
		expect(s.anchor).toBe('d');
		s = toggleSelect(s, 'g', 'b');
		expect(s.ids).toEqual(['d']);
		expect(toggleSelect(s, 'g', 'd')).toBe(NO_SELECTION);
	});
	test('another group starts a new selection', () => {
		const s = toggleSelect(toggleSelect(NO_SELECTION, 'g', 'a'), 'h', 'x');
		expect(s).toEqual({ group: 'h', ids: ['x'], anchor: 'x', cursor: 'x' });
	});
});

describe('rangeSelect', () => {
	test('from the anchor, either direction, anchor kept', () => {
		const s = toggleSelect(NO_SELECTION, 'g', 'b');
		expect(rangeSelect(s, 'g', order, 'd').ids).toEqual(['b', 'c', 'd']);
		const back = rangeSelect(rangeSelect(s, 'g', order, 'd'), 'g', order, 'a');
		expect(back.ids).toEqual(['a', 'b']);
		expect(back.anchor).toBe('b');
		expect(back.cursor).toBe('a');
	});
	test('no anchor: starts at the fallback when in the group, else selects one', () => {
		expect(rangeSelect(NO_SELECTION, 'g', order, 'c', 'a').ids).toEqual(['a', 'b', 'c']);
		expect(rangeSelect(NO_SELECTION, 'g', order, 'c', 'zz').ids).toEqual(['c']);
		const other = toggleSelect(NO_SELECTION, 'h', 'x');
		expect(rangeSelect(other, 'g', order, 'c')).toEqual({ group: 'g', ids: ['c'], anchor: 'c', cursor: 'c' });
	});
	test('an id outside the order changes nothing', () => {
		const s = toggleSelect(NO_SELECTION, 'g', 'b');
		expect(rangeSelect(s, 'g', order, 'zz')).toBe(s);
	});
});

describe('extendSelect', () => {
	test('Shift+Down grows from the focused item, Shift+Up shrinks back', () => {
		let r = extendSelect(NO_SELECTION, 'g', order, 'b', 1);
		expect(r.sel.ids).toEqual(['b', 'c']);
		expect(r.focus).toBe('c');
		r = extendSelect(r.sel, 'g', order, 'c', 1);
		expect(r.sel.ids).toEqual(['b', 'c', 'd']);
		r = extendSelect(r.sel, 'g', order, 'd', -1);
		expect(r.sel.ids).toEqual(['b', 'c']);
	});
	test('at the edge nothing moves', () => {
		const r = extendSelect(NO_SELECTION, 'g', order, 'e', 1);
		expect(r.focus).toBeNull();
		expect(r.sel).toBe(NO_SELECTION);
	});
});

describe('prune / query', () => {
	test('closed spaces leave the selection', () => {
		const s = rangeSelect(toggleSelect(NO_SELECTION, 'g', 'a'), 'g', order, 'c');
		expect(pruneSelection(s, new Set(order))).toBe(s);
		const p = pruneSelection(s, new Set(['b', 'c']));
		expect(p.ids).toEqual(['b', 'c']);
		expect(p.anchor).toBe('c');
		expect(pruneSelection(s, new Set())).toBe(NO_SELECTION);
	});
	test('selectedIn keeps the given order and group', () => {
		const s = toggleSelect(toggleSelect(NO_SELECTION, 'g', 'd'), 'g', 'a');
		expect(selectedIn(s, 'g', order)).toEqual(['a', 'd']);
		expect(selectedIn(s, 'h', order)).toEqual([]);
		expect(isSelected(s, 'd')).toBe(true);
		expect(isSelected(s, 'b')).toBe(false);
	});
	test('header label', () => {
		expect(selectedLabel(3)).toBe('3 dipilih');
	});
});
