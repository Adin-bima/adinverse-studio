import { get } from 'svelte/store';
import { beforeEach, expect, test } from 'vitest';
import {
	lastActivePane,
	markPendingClick,
	onPaneFocused,
	paneChoices,
	paneLabel,
	resetLastPane,
	setLastActiveFromClick,
	setLastActiveFromInput,
	spacePane,
	trackViewFocus
} from './last-pane';
import type { Pane, SessionView } from './types';

const pane = (id: string, over: Partial<Pane> = {}): Pane => ({
	id,
	tabId: 't1',
	workspaceId: 'w1',
	agent: null,
	agentStatus: 'unknown',
	title: null,
	focused: false,
	cwd: null,
	...over
});
const view = (name: string, focused: string | null, panes: Pane[]): SessionView => ({
	name,
	version: null,
	protocol: 1,
	workspaces: [{ id: 'w1', number: 1, label: 'api', agentStatus: 'idle', activeTabId: 't1', focused: true, worktree: null }],
	tabs: [{ id: 't1', workspaceId: 'w1', label: null, number: 2, paneCount: panes.length }],
	panes,
	focusedWorkspaceId: 'w1',
	focusedTabId: 't1',
	focusedPaneId: focused,
	layoutArea: null
});

beforeEach(resetLastPane);

test('last pane ignores focus from other clients', () => {
	trackViewFocus(view('s', 'p1', [pane('p1'), pane('p2')]), true, 10_000);
	trackViewFocus(view('s', 'p2', [pane('p1'), pane('p2')]), true, 10_500);
	expect(get(lastActivePane)).toBeNull();
	setLastActiveFromInput('s', 'p1', 20_000);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p1' });
	onPaneFocused({ session: 's', paneId: 'p2' }, false, 20_200);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p1' });
	onPaneFocused({ session: 's', paneId: 'p2' }, true, 21_500);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p1' });
	onPaneFocused({ session: 's', paneId: 'p2' }, true, 20_900);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p2' });
});

test('view focus change right after typing is adopted', () => {
	trackViewFocus(view('s', 'p1', [pane('p1'), pane('p2')]), true, 0);
	setLastActiveFromInput('s', null, 5_000);
	trackViewFocus(view('s', 'p2', [pane('p1'), pane('p2')]), true, 5_300);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p2' });
});

test('click sets the pane directly', () => {
	setLastActiveFromClick({ session: 's', paneId: 'p9' });
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p9' });
});

test('label and choices', () => {
	const v = view('s', 'p1', [pane('p1'), pane('p2', { agent: 'claude', agentStatus: 'working' }), pane('p3', { title: 'logs' })]);
	const views = { s: v };
	expect(paneLabel({ session: 's', paneId: 'p1' }, views)).toEqual({ name: 'pane 1', status: 'unknown', where: 's › api › tab 2' });
	expect(paneLabel({ session: 's', paneId: 'p2' }, views)?.name).toBe('claude');
	expect(paneLabel({ session: 's', paneId: 'p3' }, views)?.name).toBe('logs');
	expect(paneLabel({ session: 'x', paneId: 'p1' }, views)).toBeNull();
	expect(paneChoices(views, ['s', 'gone']).map((r) => r.paneId)).toEqual(['p2', 'p1', 'p3']);
});

test('mousedown adopts the next focus change within 500 ms, else keeps the focused pane', () => {
	const ps = [pane('p1'), pane('p2')];
	trackViewFocus(view('s', 'p1', ps), true, 0);
	markPendingClick('s', 'p1', 1000);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p1' });
	trackViewFocus(view('s', 'p2', ps), true, 1200);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p2' });
	markPendingClick('s', 'p2', 2000);
	trackViewFocus(view('s', 'p1', ps), true, 2600);
	expect(get(lastActivePane)).toEqual({ session: 's', paneId: 'p2' });
});

test('last pane clears when its pane disappears', () => {
	setLastActiveFromClick({ session: 's', paneId: 'p2' });
	trackViewFocus(view('s', 'p1', [pane('p1')]), true, 0);
	expect(get(lastActivePane)).toBeNull();
});

test('spacePane: focused pane of the active tab, else its first pane', () => {
	const v = view('s', 'p2', [pane('p1'), pane('p2', { focused: true }), pane('p3', { tabId: 't9' })]);
	expect(spacePane(v, 'w1')).toBe('p2');
	expect(spacePane(view('s', null, [pane('p3', { tabId: 't9' }), pane('p1')]), 'w1')).toBe('p1');
	expect(spacePane(v, 'nope')).toBeNull();
	expect(spacePane(null, 'w1')).toBeNull();
});
