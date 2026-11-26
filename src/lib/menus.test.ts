import { describe, expect, test } from 'vitest';
import {
	closeSpaceNeedsConfirm,
	closeTabNeedsConfirm,
	groupMenu,
	herdrTabMenu,
	paneMenu,
	sessionTabMenu,
	spaceAutoName,
	spaceMenu,
	withDisabled,
	type MenuModel
} from './menus';
import { groupSpaces } from './grouping';
import type { Pane, SessionView, Tab, Workspace } from './types';

const mk = (id: string, label: string, linked: boolean | null): Workspace => ({
	id,
	number: 1,
	label,
	agentStatus: 'idle',
	activeTabId: 't1',
	focused: false,
	worktree:
		linked === null
			? null
			: { checkoutPath: '/x', isLinkedWorktree: linked, repoKey: 'rk', repoName: 'repo', repoRoot: '/r' }
});
const wsLinked = mk('w1', 'feature-1-x', true);
const wsMain = mk('w2', 'main', false);
const wsPlain = mk('w3', 'plain', null);

const ids = (m: MenuModel) =>
	m.items.flatMap((i) => ('children' in i && i.children ? [i.id, ...i.children.map((c) => c.id)] : [i.id]));

test('remove worktree only for linked worktrees', () => {
	const ctx = { branch: 'fix-x', favorite: false, colorIndex: null };
	expect(ids(spaceMenu(wsLinked, ctx))).toContain('removeWorktree');
	expect(ids(spaceMenu(wsMain, { ...ctx, branch: 'main' }))).not.toContain('removeWorktree');
	expect(spaceMenu(wsLinked, ctx).header).toEqual({ title: 'feature-1-x', sub: 'fix-x' });
});
test('favorite labels follow the spec copy', () => {
	const label = (m: ReturnType<typeof spaceMenu>, id: string) => m.items.find((i) => i.id === id)?.label;
	expect(label(spaceMenu(wsMain, { branch: null, favorite: false, colorIndex: null }), 'favorite')).toBe('Favoritkan');
	expect(label(spaceMenu(wsMain, { branch: null, favorite: true, colorIndex: null }), 'unfavorite')).toBe('Hapus dari favorit');
	expect(label(sessionTabMenu('a', { running: true, favorite: false }), 'favorite')).toBe('Favoritkan');
	expect(label(sessionTabMenu('a', { running: true, favorite: true }), 'unfavorite')).toBe('Hapus dari favorit');
});

test('space menu: colors, queue only with a folder, favorite toggle', () => {
	const m = spaceMenu(wsMain, { branch: null, favorite: true, colorIndex: 2 });
	const color = m.items.find((i) => i.id === 'color');
	expect(color && 'children' in color && color.children).toHaveLength(10);
	expect(m.items.find((i) => i.id === 'queue')).toMatchObject({ disabled: true });
	const q = spaceMenu(wsMain, { branch: null, favorite: true, colorIndex: 2, queueable: true });
	expect(q.items.find((i) => i.id === 'queue')).toMatchObject({ label: 'Tambahkan ke antrian…', disabled: false });
	expect(ids(m)).toContain('unfavorite');
	expect(ids(m)).not.toContain('favorite');
	expect(m.header?.sub).toBeUndefined();
});
test('session tab menu has no rename and stop only when running', () => {
	expect(sessionTabMenu('a', { running: false, favorite: false }).items.map((i) => i.id)).not.toContain('stop');
	expect(sessionTabMenu('a', { running: true, favorite: true }).items.map((i) => i.id)).toEqual(
		expect.arrayContaining(['unfavorite', 'stop', 'closeTab'])
	);
	expect(sessionTabMenu('a', { running: true, favorite: false }).items.map((i) => i.id)).not.toContain('rename');
});
test('group menu: Space lain has no color nor new worktree', () => {
	const groups = groupSpaces([wsMain, wsPlain]);
	const other = groups.find((g) => g.key === '')!;
	const repo = groups.find((g) => g.key === 'rk')!;
	expect(groupMenu(other, { collapsed: false, colorIndex: null }).items.map((i) => i.id)).toEqual(['toggle']);
	expect(groupMenu(repo, { collapsed: true, colorIndex: null }).items.map((i) => i.id)).toEqual([
		'toggle',
		'color',
		'newWorktree'
	]);
	expect(groupMenu(repo, { collapsed: true, colorIndex: null }).items[0]).toMatchObject({ label: 'Buka grup' });
});
test('herdr tab menu', () => {
	const tab: Tab = { id: 't1', workspaceId: 'w1', label: null, number: 2, paneCount: 1 };
	expect(herdrTabMenu(tab).items.map((i) => i.id)).toEqual(['rename', 'newTab', 'saveLayout', 'sep', 'close']);
});
test('pane menu: move lists other tabs of the same space; layout lists presets and saved', () => {
	const pane: Pane = {
		id: 'p1', tabId: 't1', workspaceId: 'w1', agent: null, agentStatus: 'idle', title: null, label: null, focused: true, cwd: null, stateChangeSeq: 0
	};
	const tabs: Tab[] = [
		{ id: 't1', workspaceId: 'w1', label: 'a', number: 1, paneCount: 1 },
		{ id: 't2', workspaceId: 'w1', label: 'b', number: 2, paneCount: 1 },
		{ id: 't3', workspaceId: 'w2', label: 'c', number: 1, paneCount: 1 }
	];
	const all = ids(
		paneMenu(pane, { tabs, workspaces: [wsLinked, wsMain], layouts: { presets: [{ id: 'cols2', label: '2 kolom' }], saved: [{ name: 'mine' }] } })
	);
	expect(all).toContain('move:tab:t2');
	expect(all).not.toContain('move:tab:t1');
	expect(all).not.toContain('move:tab:t3');
	expect(all).toEqual(expect.arrayContaining(['move:newTab', 'move:newSpace', 'layout:preset:cols2', 'layout:saved:mine', 'layout:delete', 'saveLayout', 'close']));
});

const pane = (id: string, workspaceId: string, tabId: string, status: Pane['agentStatus'], cwd: string | null = null): Pane => ({
	id, tabId, workspaceId, agent: status === 'unknown' ? null : 'claude', agentStatus: status, title: null, label: null, focused: false, cwd, stateChangeSeq: 0
});
const wsWithWorking = mk('w1', 'busy', true);
const wsIdle = mk('w3', 'plain', null);
const view: SessionView = {
	name: 's', version: null, protocol: 19,
	workspaces: [wsWithWorking, wsIdle],
	tabs: [
		{ id: 't1', workspaceId: 'w1', label: null, number: 1, paneCount: 2 },
		{ id: 't2', workspaceId: 'w1', label: null, number: 2, paneCount: 1 },
		{ id: 't3', workspaceId: 'w3', label: null, number: 1, paneCount: 1 }
	],
	panes: [
		pane('p1', 'w1', 't1', 'working'),
		pane('p2', 'w1', 't1', 'blocked'),
		pane('p3', 'w1', 't2', 'idle'),
		pane('p4', 'w3', 't3', 'unknown', '/home/u/proj/')
	],
	focusedWorkspaceId: 'w1', focusedTabId: 't1', focusedPaneId: 'p1', layoutArea: null, layout: null
};

test('close space asks only when an agent is working', () => {
	expect(closeSpaceNeedsConfirm(view, wsWithWorking.id)).toEqual({ working: 1 });
	expect(closeSpaceNeedsConfirm(view, wsIdle.id)).toBeNull();
});
test('close tab asks only when an agent in that tab is working', () => {
	expect(closeTabNeedsConfirm(view, 't1')).toEqual({ working: 1 });
	expect(closeTabNeedsConfirm(view, 't2')).toBeNull();
});
test('space auto name: checkout folder, else pane cwd folder, else empty', () => {
	expect(spaceAutoName(view, wsWithWorking)).toBe('x');
	expect(spaceAutoName(view, wsIdle)).toBe('proj');
	expect(spaceAutoName({ ...view, panes: [] }, wsIdle)).toBe('');
});
test('withDisabled disables matching ids at any depth', () => {
	const m = withDisabled(spaceMenu(wsMain, { branch: null, favorite: false, colorIndex: null }), ['favorite', 'color:1']);
	expect(m.items.find((i) => i.id === 'favorite')).toMatchObject({ disabled: true });
	const color = m.items.find((i) => i.id === 'color');
	expect(color && 'children' in color && color.children?.[1]).toMatchObject({ id: 'color:1', disabled: true });
	expect(m.items.find((i) => i.id === 'rename')).not.toMatchObject({ disabled: true });
});
test('space menu header uses the sidebar name', () => {
	const renamed = mk('w9', 'my label', true);
	expect(spaceMenu(renamed, { branch: null, favorite: false, colorIndex: null }).header?.title).toBe('my label');
	const auto = mk('w9', 'x', true);
	expect(spaceMenu(auto, { branch: null, favorite: false, colorIndex: null }).header?.title).toBe('x');
	expect(spaceMenu({ ...auto, label: '' }, { branch: null, favorite: false, colorIndex: null }).header?.title).toBe('x');
});
