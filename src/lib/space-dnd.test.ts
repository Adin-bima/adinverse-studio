import { describe, expect, test } from 'vitest';
import {
	autoScrollStep,
	dragBlockedReason,
	dragIds,
	dropPosition,
	dropWhere,
	ghostLabel,
	MAIN_PINNED,
	MIXED_GROUPS,
	movedText,
	pastThreshold,
	planDrop,
	slotAt
} from './space-dnd';
import { SORT_FIRST } from './space-move';
import { NO_SELECTION, type Selection } from './space-select';

// Server order: repo group main m, movable a b c d, interleaved with another group's x, y.
const global = ['m', 'a', 'x', 'b', 'c', 'y', 'd'];
const members = ['a', 'b', 'c', 'd'];
const visible = members;

describe('drag start', () => {
	test('threshold: more than 4 px of travel', () => {
		expect(pastThreshold(0, 0)).toBe(false);
		expect(pastThreshold(4, 0)).toBe(false);
		expect(pastThreshold(3, 3)).toBe(true);
		expect(pastThreshold(0, -5)).toBe(true);
	});

	test('a selected item drags the whole selection in list order', () => {
		const sel: Selection = { group: 'r', ids: ['d', 'b'], anchor: 'd', cursor: 'b' };
		expect(dragIds(sel, 'r', 'd', ['m', ...members])).toEqual(['b', 'd']);
	});

	test('an unselected item drags alone', () => {
		const sel: Selection = { group: 'r', ids: ['b', 'c'], anchor: 'b', cursor: 'c' };
		expect(dragIds(sel, 'r', 'a', ['m', ...members])).toEqual(['a']);
		expect(dragIds(NO_SELECTION, 'r', 'a', members)).toEqual(['a']);
		// Selection in another group does not count.
		expect(dragIds({ ...sel, group: 'other' }, 'r', 'b', members)).toEqual(['b']);
	});

	test('blocked: other sort, main checkout, mixed groups', () => {
		const groupOf = (id: string) => (id === 'x' || id === 'y' ? '' : id === 'z' ? undefined : 'r');
		const base = { groupOf, mainIds: new Set(['m']), sort: 'herdr' as const };
		expect(dragBlockedReason({ ...base, pressed: 'a', ids: ['a', 'b'] })).toBeNull();
		expect(dragBlockedReason({ ...base, pressed: 'a', ids: ['a'], sort: 'name' })).toBe(SORT_FIRST);
		expect(dragBlockedReason({ ...base, pressed: 'm', ids: ['m'] })).toBe(MAIN_PINNED);
		expect(dragBlockedReason({ ...base, pressed: 'a', ids: ['a', 'x'] })).toBe(MIXED_GROUPS);
		expect(dragBlockedReason({ ...base, pressed: 'z', ids: ['z'] })).toBe(MIXED_GROUPS);
	});
});

describe('slotAt', () => {
	const rects = [
		{ top: 0, bottom: 20 },
		{ top: 20, bottom: 40 },
		{ top: 40, bottom: 60 }
	];
	test('counts items whose middle is above the pointer', () => {
		expect(slotAt(-5, rects)).toBe(0);
		expect(slotAt(9, rects)).toBe(0);
		expect(slotAt(11, rects)).toBe(1);
		expect(slotAt(35, rects)).toBe(2);
		expect(slotAt(55, rects)).toBe(3);
		expect(slotAt(500, rects)).toBe(3);
		expect(slotAt(10, [])).toBe(0);
	});
});

describe('planDrop single item', () => {
	test('down: workspace.move with the slot in the current server order', () => {
		// a between b and c = in front of c, which sits at 4 with a still in the list.
		expect(planDrop(global, members, visible, ['a'], 2)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'a', insert_index: 4 }
		});
	});
	test('up: in front of the item below the line', () => {
		expect(planDrop(global, members, visible, ['d'], 1)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'd', insert_index: 3 }
		});
	});
	test('top of the group lands right after the main checkout', () => {
		expect(planDrop(global, members, visible, ['c'], 0)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'c', insert_index: 1 }
		});
	});
	test('end of the group: insert_index = list length when the last member is last', () => {
		expect(planDrop(global, members, visible, ['b'], 4)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'b', insert_index: global.length }
		});
		// Something of another group after the last member: in front of it.
		expect(planDrop([...global, 'z'], members, visible, ['b'], 4)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'b', insert_index: 7 }
		});
	});
});

describe('planDrop block', () => {
	test('up: move_block before the item below the line', () => {
		expect(planDrop(global, members, visible, ['c', 'd'], 0)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['c', 'd'], before_workspace_id: 'a' }
		});
	});
	test('down: move_block before the item below the line', () => {
		expect(planDrop(global, members, visible, ['a', 'b'], 3)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'b'], before_workspace_id: 'd' }
		});
	});
	test('end: before_workspace_id null', () => {
		expect(planDrop(global, members, visible, ['a', 'b'], 4)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'b'], before_workspace_id: null }
		});
	});
	test('non-contiguous items are gathered in their current order', () => {
		expect(planDrop(global, members, visible, ['c', 'a'], 4)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'c'], before_workspace_id: null }
		});
		// Dropped inside its own span: still gathered in front of b.
		expect(planDrop(global, members, visible, ['a', 'c'], 1)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'c'], before_workspace_id: 'b' }
		});
		// The before id is never one of the moved ids.
		expect(planDrop(global, members, visible, ['a', 'c'], 2)).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'c'], before_workspace_id: 'd' }
		});
	});
});

describe('planDrop no-ops and forbidden drops', () => {
	test('dropping at the original position does nothing', () => {
		expect(planDrop(global, members, visible, ['a'], 0)).toBeNull();
		expect(planDrop(global, members, visible, ['a'], 1)).toBeNull();
		expect(planDrop(global, members, visible, ['d'], 4)).toBeNull();
		expect(planDrop(global, members, visible, ['b', 'c'], 1)).toBeNull();
		expect(planDrop(global, members, visible, ['b', 'c'], 2)).toBeNull();
		expect(planDrop(global, members, visible, ['b', 'c'], 3)).toBeNull();
	});
	test('never before the main checkout: it is not a member nor a slot', () => {
		expect(planDrop(global, members, visible, ['m'], 0)).toBeNull();
		// A visible list that still holds the main checkout is cleaned first.
		expect(planDrop(global, members, ['m', ...visible], ['c'], 0)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'c', insert_index: 1 }
		});
	});
	test('items of another group are not moved', () => {
		expect(planDrop(global, members, visible, ['x'], 0)).toBeNull();
	});
	test('slot out of range or everything selected', () => {
		expect(planDrop(global, members, visible, ['a'], 9)).toBeNull();
		expect(planDrop(global, members, visible, ['a'], -1)).toBeNull();
		expect(planDrop(global, members, visible, members, 0)).toBeNull();
	});
});

describe('dropWhere with filtered lists', () => {
	test('below the last shown item = right after it, hidden members keep their place', () => {
		// b and d hidden by a search: a dropped after c lands in front of d.
		expect(dropWhere(['a', 'c'], members, new Set(['a']), 2)).toEqual({ kind: 'before', id: 'd' });
		expect(planDrop(global, members, ['a', 'c'], ['a'], 2)).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'a', insert_index: 6 }
		});
	});
	test('nothing staying in view: no target', () => {
		expect(dropWhere(['a'], members, new Set(['a']), 1)).toBeNull();
	});
});

describe('planDrop no-op with hidden members', () => {
	test('dropping in place among the shown items = null', () => {
		// b hidden: a dropped right where it is (slot 0 or 1 of [a, c]) changes nothing visible.
		expect(planDrop(global, members, ['a', 'c'], ['a'], 0)).toBeNull();
		expect(planDrop(global, members, ['a', 'c'], ['a'], 1)).toBeNull();
		expect(planDrop(global, members, ['a', 'c'], ['a'], 2)).not.toBeNull();
	});
});

describe('labels and helpers', () => {
	test('ghost and announcement', () => {
		expect(ghostLabel(['api'])).toBe('api');
		expect(ghostLabel(['a', 'b', 'c'])).toBe('3 space');
		expect(movedText(2)).toBe('Dipindah ke posisi 2');
	});
	test('dropPosition counts the main checkout and skips moved items', () => {
		expect(dropPosition(visible, ['d'], 1, 1)).toBe(3);
		expect(dropPosition(visible, ['a', 'b'], 4)).toBe(3);
		expect(dropPosition(visible, ['c'], 0)).toBe(1);
	});
	test('auto-scroll near the edges only', () => {
		const box = { top: 100, bottom: 500 };
		expect(autoScrollStep(300, box)).toBe(0);
		expect(autoScrollStep(100, box)).toBeLessThan(0);
		expect(autoScrollStep(500, box)).toBeGreaterThan(0);
		expect(autoScrollStep(120, box)).toBeGreaterThan(autoScrollStep(100, box));
		expect(autoScrollStep(10, { top: 0, bottom: 40 })).toBe(0);
	});
});
