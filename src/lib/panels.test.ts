import { expect, test } from 'vitest';
import { canAttach, canFit, nextTerminalPref, panelOrder, panelSlot, resizeDelta, sidebarEdge, terminalMinimized, toggleHidden, viewerHiddenEff, type PanelId } from './panels';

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

test('minimize only with viewer tabs; last tab close restores', () => {
	expect(terminalMinimized(true, 0)).toBe(false);
	expect(terminalMinimized(true, 2)).toBe(true);
	expect(nextTerminalPref(true, 1, 0)).toBe(false);
	expect(nextTerminalPref(true, 2, 1)).toBe(true);
});
test('no fit while minimized or hidden', () => {
	expect(canFit({ visible: true, minimized: true, w: 800, h: 600 })).toBe(false);
	expect(canFit({ visible: false, minimized: false, w: 800, h: 600 })).toBe(false);
	expect(canFit({ visible: true, minimized: false, w: 0, h: 600 })).toBe(false);
	expect(canFit({ visible: true, minimized: false, w: 800, h: 600 })).toBe(true);
});

test('no attach while minimized or before a measured size', () => {
	expect(canAttach({ minimized: true, sized: true })).toBe(false);
	expect(canAttach({ minimized: false, sized: false })).toBe(false);
	expect(canAttach({ minimized: false, sized: true })).toBe(true);
});

test('viewer hidden only counts with tabs', () => {
	expect(viewerHiddenEff(true, 0)).toBe(false);
	expect(viewerHiddenEff(true, 2)).toBe(true);
	expect(viewerHiddenEff(false, 2)).toBe(false);
});

test('terminal and viewer are never both hidden', () => {
	expect(toggleHidden('terminal', { terminal: false, viewer: false })).toEqual({ terminal: true, viewer: false });
	expect(toggleHidden('viewer', { terminal: false, viewer: false })).toEqual({ terminal: false, viewer: true });
	expect(toggleHidden('viewer', { terminal: true, viewer: false })).toEqual({ terminal: false, viewer: true });
	expect(toggleHidden('terminal', { terminal: false, viewer: true })).toEqual({ terminal: true, viewer: false });
	expect(toggleHidden('terminal', { terminal: true, viewer: false })).toEqual({ terminal: false, viewer: false });
	expect(toggleHidden('viewer', { terminal: false, viewer: true })).toEqual({ terminal: false, viewer: false });
});
