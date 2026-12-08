import { describe, expect, test } from 'vitest';
import {
	bulkSpaceMenu,
	closeSpaceNeedsConfirm,
	closeTabNeedsConfirm,
	groupMenu,
	herdrTabMenu,
	paneMenu,
	sessionTabMenu,
	spaceAutoName,
	sortMenu,
	teamMenu,
	spaceMenu,
	FAV_LOCKED,
	treeEntryMenu,
	viewerContentMenu,
	MENTION_LABEL,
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
		'newWorktree',
		'newTeam'
	]);
	expect(groupMenu(repo, { collapsed: true, colorIndex: null }).items.find((i) => i.id === 'newTeam')).toMatchObject({
		label: 'Tim baru…'
	});
	expect(groupMenu(repo, { collapsed: true, colorIndex: null }).items[0]).toMatchObject({ label: 'Buka grup' });
});
test('herdr tab menu', () => {
	const tab: Tab = { id: 't1', workspaceId: 'w1', label: null, number: 2, paneCount: 1 };
	expect(herdrTabMenu(tab).items.map((i) => i.id)).toEqual(['rename', 'newTab', 'saveLayout', 'copyTabId', 'agentRef', 'sep', 'close']);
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

test('menus carry the copy items', () => {
	const copyIds = (m: MenuModel) =>
		m.items.flatMap((i) => ('label' in i ? [i.id, ...(i.children?.map((c) => c.id) ?? [])] : []));
	const tabs: Tab[] = [{ id: 'w1:t1', workspaceId: 'w1', label: null, number: 1, paneCount: 1 }];
	const p = pane('w1:p1', 'w1', 'w1:t1', 'idle');
	const layouts = { presets: [], saved: [] };
	expect(copyIds(paneMenu(p, { tabs, workspaces: [wsLinked], layouts }))).toEqual(
		expect.arrayContaining(['copyPaneId', 'copySpaceId', 'agentRef:read', 'agentRef:send'])
	);
	expect(copyIds(spaceMenu(wsMain, { branch: null, favorite: false, colorIndex: null }))).toEqual(
		expect.arrayContaining(['copySpaceId', 'agentRef:send'])
	);
	expect(copyIds(herdrTabMenu(tabs[0]))).toEqual(expect.arrayContaining(['copyTabId', 'agentRef:read']));
});

describe('bulkSpaceMenu', () => {
	const move = { herdrOrder: true, top: true, bottom: true, before: [{ id: 'w9', label: 'other' }] };
	type Item = Extract<MenuModel['items'][number], { label: string }>;
	const find = (m: MenuModel, id: string): Item | undefined => {
		const walk = (items: MenuModel['items']): Item | undefined => {
			for (const i of items) {
				if (!('label' in i)) continue;
				if (i.id === id) return i;
				const hit = i.children ? walk(i.children) : undefined;
				if (hit) return hit;
			}
			return undefined;
		};
		return walk(m.items);
	};
	test('bulk menu disables close when a selected favorite is locked', () => {
		const m = bulkSpaceMenu([wsLinked, mk('w4', 'f2', true)], { allFavorite: false, colorIndex: null, move, locked: ['feature-1-x'] });
		expect(find(m, 'close')).toMatchObject({ disabled: true, title: 'Favorit belum selesai: feature-1-x' });
		expect(find(m, 'removeWorktrees')).toMatchObject({ disabled: true, title: 'Favorit belum selesai: feature-1-x' });
		const free = bulkSpaceMenu([wsLinked, mk('w4', 'f2', true)], { allFavorite: false, colorIndex: null, move, locked: [] });
		expect(find(free, 'close')?.disabled).toBeFalsy();
		expect(find(free, 'removeWorktrees')?.disabled).toBe(false);
	});
	test('counts in labels and header', () => {
		const m = bulkSpaceMenu([wsLinked, wsMain, mk('w3', 'x', null)], { allFavorite: false, colorIndex: null, move });
		expect(m.header?.title).toBe('3 space dipilih');
		expect(find(m, 'close')?.label).toBe('Tutup 3 space');
		expect(find(m, 'removeWorktrees')?.label).toBe('Hapus 3 worktree…');
		expect(find(m, 'favorite')?.label).toBe('Favoritkan');
		expect(find(m, 'copyIds')?.label).toBe('Salin ID');
		expect(find(m, 'agentRef')?.label).toBe('Salin referensi untuk agent');
		expect(find(m, 'color:none')?.label).toBe('Tanpa warna');
	});
	test('worktree removal only when every selected space is a linked worktree', () => {
		const mixed = bulkSpaceMenu([wsLinked, wsMain], { allFavorite: false, colorIndex: null, move });
		expect(find(mixed, 'removeWorktrees')?.disabled).toBe(true);
		const linked = bulkSpaceMenu([wsLinked, mk('w4', 'f2', true)], { allFavorite: true, colorIndex: 2, move });
		expect(find(linked, 'removeWorktrees')?.disabled).toBe(false);
		expect(find(linked, 'unfavorite')?.label).toBe('Hapus dari favorit');
		expect(find(linked, 'color:2')?.disabled).toBe(true);
	});
	test('reorder items: targets, and disabled with a hint while the group is sorted', () => {
		const m = bulkSpaceMenu([wsLinked], { allFavorite: false, colorIndex: null, move: { ...move, top: false } });
		expect(find(m, 'moveTop')).toMatchObject({ label: 'Pindah ke atas grup', disabled: true });
		expect(find(m, 'moveBottom')).toMatchObject({ label: 'Pindah ke bawah grup', disabled: false });
		expect(find(m, 'moveBefore:w9')?.label).toBe('other');
		const sorted = bulkSpaceMenu([wsLinked], {
			allFavorite: false,
			colorIndex: null,
			move: { ...move, herdrOrder: false }
		});
		for (const id of ['moveTop', 'moveBottom', 'moveBefore']) {
			expect(find(sorted, id)).toMatchObject({ disabled: true, title: "Ubah urutan ke 'Urutan herdr' dulu" });
		}
		expect(find(sorted, 'moveBefore:w9')).toBeUndefined();
	});
});

describe('sortMenu', () => {
	test('four modes, current disabled', () => {
		const m = sortMenu('name');
		expect(m.items.map((i) => ('label' in i ? i.label : '-'))).toEqual([
			'Urutan herdr',
			'Nama A–Z',
			'Aktivitas terakhir',
			'Status'
		]);
		expect(m.items.map((i) => ('disabled' in i ? !!i.disabled : false))).toEqual([false, true, false, false]);
	});
});

test('agent reference item warns about local paths', () => {
	const m = spaceMenu(wsMain, { branch: null, favorite: false, colorIndex: null });
	const item = m.items.find((i) => i.id === 'agentRef');
	expect(item && 'title' in item ? item.title : '').toMatch(/path lokal/);
});

test('mention item is offered by viewer content and tree entry menus', () => {
	expect(MENTION_LABEL).toBe('Mention ke agent (Alt+K)');
	const v = viewerContentMenu('docs/readme.md', { canCopy: false });
	expect(v.header).toEqual({ title: 'readme.md' });
	expect(v.items).toEqual([
		{ id: 'copy', label: 'Salin', disabled: true },
		{ id: 'sep' },
		{ id: 'mention', label: 'Mention ke agent (Alt+K)' }
	]);
	const w = viewerContentMenu('a.ts', { canCopy: true, canSelectAll: true });
	expect(ids(w)).toEqual(['copy', 'selectAll', 'sep', 'mention']);
	expect(w.items[0]).toMatchObject({ disabled: false });
	const t = treeEntryMenu('src/lib/');
	expect(t.header).toEqual({ title: 'lib' });
	expect(ids(t)).toEqual(['mention']);
});

describe('team_menu', () => {
	test('open group offers close, then confirm-close', () => {
		const m = teamMenu({ collapsed: false, name: 'epic-toko', mode: 'manual', paused: false });
		expect(m.header).toEqual({ title: 'epic-toko' });
		expect(m.items.map((i) => i.id)).toEqual(['toggle', 'sep', 'mode', 'pause', 'sep', 'closeTeam']);
		expect(m.items[0]).toMatchObject({ label: 'Tutup grup' });
		expect(m.items[5]).toMatchObject({ label: 'Tutup tim…', danger: true });
	});
	test('team_menu_auto_items', () => {
		const m = teamMenu({ collapsed: false, name: 'bugfix', mode: 'fullAuto', paused: true });
		expect(m.items.map((i) => i.id)).toEqual(['toggle', 'sep', 'mode', 'pause', 'sep', 'closeTeam']);
		expect(m.items[2]).toMatchObject({ label: 'Mode: Manual' });
		expect(m.items[3]).toMatchObject({ label: 'Lanjutkan tim' });
		const n = teamMenu({ collapsed: false, name: 'x', mode: 'manual', paused: false });
		expect(n.items[2]).toMatchObject({ label: 'Mode: Full auto…' });
		expect(n.items[3]).toMatchObject({ label: 'Jeda tim' });
	});
	test('collapsed group offers open', () => {
		const m = teamMenu({ collapsed: true, name: 'epic-toko', mode: 'manual', paused: false });
		expect(m.items[0]).toMatchObject({ id: 'toggle', label: 'Buka grup' });
	});
});

test('favorite lock in the space menu', () => {
	const item = (m: MenuModel, id: string) => m.items.find((i) => 'id' in i && i.id === id) as { disabled?: boolean; title?: string; label: string } | undefined;
	expect(FAV_LOCKED).toBe('Favorit belum selesai');
	const locked = spaceMenu(wsLinked, { branch: null, favorite: true, colorIndex: null, done: false });
	expect(item(locked, 'close')).toMatchObject({ disabled: true, title: 'Favorit belum selesai' });
	expect(item(locked, 'removeWorktree')).toMatchObject({ disabled: true, title: 'Favorit belum selesai' });
	expect(item(locked, 'markDone')?.label).toBe('Tandai selesai');
	expect(ids(locked)).not.toContain('markActive');
	const done = spaceMenu(wsLinked, { branch: null, favorite: true, colorIndex: null, done: true });
	expect(item(done, 'close')?.disabled).toBeFalsy();
	expect(item(done, 'removeWorktree')?.disabled).toBeFalsy();
	expect(item(done, 'markActive')?.label).toBe('Tandai belum selesai');
	const plain = spaceMenu(wsLinked, { branch: null, favorite: false, colorIndex: null, done: null });
	expect(ids(plain)).not.toContain('markDone');
	expect(ids(plain)).not.toContain('markActive');
	expect(item(plain, 'close')?.disabled).toBeFalsy();
});
