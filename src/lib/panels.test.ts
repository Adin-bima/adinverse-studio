import { expect, test } from 'vitest';
import { panelOrder, panelSlot, resizeDelta, sidebarEdge, type PanelId } from './panels';

test('panel order mirrors', () => {
	expect(panelOrder(false)).toEqual(['sidebar', 'terminal', 'viewer', 'tree']);
	expect(panelOrder(true)).toEqual(['tree', 'viewer', 'terminal', 'sidebar']);
});
test('sidebar edge', () => {
	expect(sidebarEdge(false)).toBe('left');
	expect(sidebarEdge(true)).toBe('right');
});
test('panel slot follows the order without touching DOM sequence', () => {
	expect(panelSlot(false, 'sidebar')).toBe(0);
	expect(panelSlot(true, 'sidebar')).toBe(3);
	expect(panelSlot(false, 'terminal')).toBe(1);
	expect(panelSlot(true, 'terminal')).toBe(2);
});
test('panel slots are a permutation of 0..3 for both layouts', () => {
	const ids: PanelId[] = ['sidebar', 'terminal', 'viewer', 'tree'];
	for (const mirrored of [false, true]) {
		const slots = ids.map((id) => panelSlot(mirrored, id)).sort();
		expect(slots).toEqual([0, 1, 2, 3]);
	}
});
test('resizeDelta inverts the delta for a right-edge sidebar', () => {
	expect(resizeDelta('left', 20)).toBe(20);
	expect(resizeDelta('right', 20)).toBe(-20);
	expect(resizeDelta('right', -16)).toBe(16);
	expect(resizeDelta('left', 0) === 0).toBe(true);
	expect(resizeDelta('right', 0) === 0).toBe(true);
});
