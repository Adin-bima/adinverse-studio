import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';

vi.mock('./api', () => ({
	herdrCall: vi.fn(async () => ({})),
	setActiveSession: vi.fn(async () => null),
	savePersisted: vi.fn(async () => null),
	errorText: (e: unknown) => String(e),
	fsStat: vi.fn(async () => 'file'),
	openExternal: vi.fn(async () => undefined)
}));
vi.mock('./toast', () => ({ toast: vi.fn() }));
import * as api from './api';
import type { Crop } from './crop';
import { lastActivePane, resetLastPane, trackViewFocus } from './last-pane';
import { focusSpace } from './navigate';
import { explorerOpen, pendingJump, revealRequest, views, viewer } from './stores';
import { linkHint, openTerminalLink, openTerminalPath, paneForCell } from './term-open';
import { toast } from './toast';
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
	vi.clearAllMocks();
	resetLastPane();
	views.set({ s: view() });
	explorerOpen.set(false);
	pendingJump.set(null);
	revealRequest.set(null);
});

const stat = (found: Record<string, 'file' | 'dir'>) =>
	vi.mocked(api.fsStat).mockImplementation(async (_root, rel) => {
		if (rel in found) return found[rel];
		throw 'path tidak ditemukan';
	});
const openTabs = () => get(viewer).groups.flatMap((g) => g.tabs.map((t) => t.rel));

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

test('OSC 8 links: web through openExternal, files root-checked, other schemes refused', async () => {
	await openTerminalLink('s', 'https://x.dev/a');
	expect(api.openExternal).toHaveBeenCalledWith('https://x.dev/a');
	for (const u of ['javascript:alert(1)', 'mailto:a@b.c', 'smb://h/s', 'file://host/r/a/x.md']) {
		await openTerminalLink('s', u);
		expect(toast).toHaveBeenLastCalledWith('Link tidak didukung');
	}
	await openTerminalLink('s', 'file:///etc/passwd');
	expect(toast).toHaveBeenLastCalledWith('File di luar folder space');
	expect(api.fsStat).not.toHaveBeenCalled();
	expect(api.openExternal).toHaveBeenCalledTimes(1);
	await openTerminalLink('s', 'file:///r/a/docs/x%20y.md');
	expect(api.fsStat).toHaveBeenCalledWith('/r/a', 'docs/x y.md');
});

test('a folder shows in the explorer, nothing opens in the viewer', async () => {
	stat({ 'docs/sdd': 'dir' });
	const before = openTabs();
	await openTerminalPath('s', { path: '/r/a/docs/sdd' });
	expect(get(revealRequest)).toEqual({ root: '/r/a', rel: 'docs/sdd' });
	expect(get(explorerOpen)).toBe(true);
	expect(openTabs()).toEqual(before);
});

test('a file opens with its line range and is revealed in the tree', async () => {
	stat({ 'src/x.ts': 'file' });
	await openTerminalPath('s', { path: 'src/x.ts', line: 12, lineEnd: 20 });
	expect(get(pendingJump)).toEqual({ root: '/r/a', rel: 'src/x.ts', line: 12, lineEnd: 20 });
	expect(get(revealRequest)).toEqual({ root: '/r/a', rel: 'src/x.ts' });
	expect(openTabs()).toContain('src/x.ts');
});

test('a line jump is not left pending for a table file', async () => {
	stat({ 'data/x.csv': 'file', 'docs/a.md': 'file' });
	pendingJump.set({ root: '/r/a', rel: 'old.ts', line: 1 });
	await openTerminalPath('s', { path: 'data/x.csv', line: 7 });
	expect(get(pendingJump)).toBeNull();
	await openTerminalPath('s', { path: 'docs/a.md', line: 3 });
	expect(get(pendingJump)).toBeNull();
});

test('the pane folder is tried first, then the space root; bare names only in the pane folder', async () => {
	// Pane b's folder /r/a/pkg is tried before the space root /r/a.
	views.set({ s: view({ panes: [pane('a', '/r/a', { focused: true }), pane('b', '/r/a/pkg')] }) });
	const at = { col: 35, row: 5, crop };
	stat({ 'src/y.ts': 'file' });
	await openTerminalPath('s', { path: 'src/y.ts' }, at);
	expect(vi.mocked(api.fsStat).mock.calls.map((c) => c[1])).toEqual(['pkg/src/y.ts', 'src/y.ts']);
	expect(openTabs()).toContain('src/y.ts');
	vi.mocked(api.fsStat).mockClear();
	stat({ 'README.md': 'file' });
	await openTerminalPath('s', { path: 'README.md' }, at);
	expect(vi.mocked(api.fsStat).mock.calls.map((c) => c[1])).toEqual(['pkg/README.md']);
	expect(toast).toHaveBeenLastCalledWith('path tidak ditemukan');
});

test('hover hint names the action and the absolute path inside the root only', async () => {
	stat({ 'src/x.ts': 'file', docs: 'dir' });
	expect(await linkHint('s', null, { path: 'src/x.ts' })).toBe('Buka di viewer\n/r/a/src/x.ts');
	expect(await linkHint('s', null, { path: 'docs' + '/' })).toBe('Tampilkan di explorer\n/r/a/docs');
	expect(await linkHint('s', null, { path: '/etc/passwd' })).toBe('File di luar folder space');
});
