import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';

vi.mock('./api', () => ({
	herdrCall: vi.fn(async () => ({})),
	setActiveSession: vi.fn(async () => null),
	savePersisted: vi.fn(async () => null),
	errorText: (e: unknown) => String(e)
}));
import * as api from './api';
import type { Crop } from './crop';
import { lastActivePane, resetLastPane, trackViewFocus } from './last-pane';
import { focusSpace } from './navigate';
import { views } from './stores';
import { paneForCell } from './term-open';
import type { Pane, SessionView, TabLayout } from './types';

const pane = (id: string, cwd: string, over: Partial<Pane> = {}): Pane => ({
	id, tabId: 't1', workspaceId: 'w1', agent: null, agentStatus: 'unknown', title: null, label: null,
	focused: false, cwd, stateChangeSeq: 0, ...over
});
const layout: TabLayout = {
	tabId: 't1',
	workspaceId: 'w1',
	zoomed: false,
	area: { x: 10, y: 1, width: 40, height: 20 },
	panes: [
		{ paneId: 'a', focused: true, rect: { x: 10, y: 1, width: 20, height: 20 } },
		{ paneId: 'b', focused: false, rect: { x: 30, y: 1, width: 20, height: 20 } }
	],
	splits: []
};
const crop: Crop = { left: 10, top: 1, right: 0, bottom: 1, ptyCols: 50, ptyRows: 22 };
const view = (over: Partial<SessionView> = {}): SessionView =>
	({
		name: 's',
		workspaces: [{ id: 'w1', number: 1, label: 'x', agentStatus: 'idle', activeTabId: 't1', focused: true, worktree: null }],
		tabs: [],
		panes: [pane('a', '/r/a', { focused: true }), pane('b', '/r/b')],
		focusedPaneId: 'a',
		layout,
		layoutArea: layout.area,
		...over
	}) as unknown as SessionView;

beforeEach(() => {
	resetLastPane();
	views.set({ s: view() });
});

test('a terminal cell resolves to the pane under it', () => {
	expect(paneForCell('s', { col: 35, row: 5, crop })).toEqual({ paneId: 'b', cwd: '/r/b', exact: true });
	expect(paneForCell('s', { col: 12, row: 5, crop })).toEqual({ paneId: 'a', cwd: '/r/a', exact: true });
});

test('no cell, a border or a foreign layout: the focused pane stands in', () => {
	expect(paneForCell('s', null)).toEqual({ paneId: 'a', cwd: '/r/a', exact: false });
	expect(paneForCell('s', { col: 35, row: 21, crop })).toEqual({ paneId: 'a', cwd: '/r/a', exact: false });
	const foreign = { ...crop, ptyCols: 90 };
	expect(paneForCell('s', { col: 35, row: 5, crop: foreign })).toEqual({ paneId: 'a', cwd: '/r/a', exact: false });
	expect(paneForCell('missing', { col: 35, row: 5, crop })).toEqual({ paneId: null, cwd: null, exact: false });
});

test('focusing a space makes its pane the last active one, then the pane herdr focuses', async () => {
	trackViewFocus(view(), false);
	await focusSpace('s', 'w1');
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'a' });
	expect(api.herdrCall).toHaveBeenCalledWith('s', 'workspace.focus', { workspace_id: 'w1' });
	// herdr reports another focused pane right after: adopted without typing.
	trackViewFocus(view({ focusedPaneId: 'b' }), false);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'b' });
});
