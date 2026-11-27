import { describe, expect, it } from 'vitest';
import { moveIndex, splitPath, suggestKey, withTrailingSep } from './path-complete';

const open = (index = -1) => ({ items: ['/a/one', '/a/two', '/a/three'], index, open: true });

describe('moveIndex', () => {
	it('starts at the first or last row and wraps', () => {
		expect(moveIndex(3, -1, 1)).toBe(0);
		expect(moveIndex(3, -1, -1)).toBe(2);
		expect(moveIndex(3, 2, 1)).toBe(0);
		expect(moveIndex(3, 0, -1)).toBe(2);
		expect(moveIndex(0, -1, 1)).toBe(-1);
	});
});

describe('suggestKey', () => {
	it('ignores keys while the list is closed or empty', () => {
		expect(suggestKey('ArrowDown', { items: ['/x'], index: 0, open: false })).toBeNull();
		expect(suggestKey('Tab', { items: [], index: -1, open: true })).toBeNull();
	});

	it('moves with the arrow keys', () => {
		expect(suggestKey('ArrowDown', open())).toEqual({ type: 'move', index: 0 });
		expect(suggestKey('ArrowUp', open(0))).toEqual({ type: 'move', index: 2 });
	});

	it('Tab drills into the highlighted row, else the first', () => {
		expect(suggestKey('Tab', open())).toEqual({ type: 'accept', path: '/a/one', drill: true });
		expect(suggestKey('Tab', open(1))).toEqual({ type: 'accept', path: '/a/two', drill: true });
	});

	it('Enter accepts only a highlighted row so the form can still submit', () => {
		expect(suggestKey('Enter', open())).toBeNull();
		expect(suggestKey('Enter', open(2))).toEqual({ type: 'accept', path: '/a/three', drill: false });
	});

	it('Escape closes the list; other keys pass through', () => {
		expect(suggestKey('Escape', open())).toEqual({ type: 'close' });
		expect(suggestKey('a', open())).toBeNull();
	});
});

describe('path helpers', () => {
	it('adds one trailing separator', () => {
		expect(withTrailingSep('/home/me', '/')).toBe('/home/me/');
		expect(withTrailingSep('/home/me/', '/')).toBe('/home/me/');
		expect(withTrailingSep('C:\\Users', '\\')).toBe('C:\\Users\\');
	});

	it('splits parent and name', () => {
		expect(splitPath('/home/me/proj')).toEqual({ parent: '/home/me/', name: 'proj' });
		expect(splitPath('C:\\Users\\me')).toEqual({ parent: 'C:\\Users\\', name: 'me' });
	});
});
