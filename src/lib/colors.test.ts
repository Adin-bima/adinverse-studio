import { expect, test } from 'vitest';
import { SPACE_COLORS, colorKey, colorOf, refreshColors, visibleColors } from './colors';
import type { SessionView, Workspace } from './types';

const base = { number: 1, label: 'l', agentStatus: 'idle', activeTabId: 't', focused: false } as const;
const wsRepo: Workspace = {
	...base, id: 'w1',
	worktree: { checkoutPath: '/x', isLinkedWorktree: true, repoKey: 'rk', repoName: 'r', repoRoot: '/r' }
};
const wsPlain: Workspace = { ...base, id: 'w2', worktree: null };

test('color key per repo or per non-git space', () => {
	expect(colorKey('s', wsRepo)).toBe('repo:rk');
	expect(colorKey('s', wsPlain)).toBe('ws:s:w2');
});
test('colorOf', () => {
	expect(colorOf({ 'repo:rk': 3 }, 's', wsRepo)).toBe(3);
	expect(colorOf({}, 's', wsPlain)).toBeNull();
	expect(colorOf({ 'ws:s:w2': 9 }, 's', wsPlain)).toBeNull();
});
test('8 colors with tokens', () => {
	expect(SPACE_COLORS.map((c) => c.token)).toEqual(Array.from({ length: 8 }, (_, i) => `--space-c${i}`));
	expect(SPACE_COLORS[7].name).toBe('Merah muda');
});

const viewAt = (cwd: string) =>
	({
		workspaces: [wsPlain, wsRepo],
		panes: [{ id: 'p', tabId: 't', workspaceId: 'w2', agent: null, agentStatus: 'unknown', title: null, label: null, focused: true, cwd, stateChangeSeq: 0 }],
		focusedPaneId: 'p'
	}) as unknown as SessionView;

test('refreshColors never drops a plain-space color; it only fills a missing folder', () => {
	const p = { colors: { 'ws:s:w2': 2, 'repo:rk': 1 }, colorPaths: { 'ws:s:w2': '/home/u/a' } };
	expect(refreshColors(p, { s: viewAt('/home/u/a') })).toBe(p);
	expect(refreshColors(p, { s: viewAt('/srv/b') })).toBe(p);
	expect(refreshColors(p, { s: viewAt('/home/u/a/sub') })).toBe(p);
	expect(refreshColors(p, {})).toBe(p);
	// Old key without a folder: kept, folder filled.
	const old = { colors: { 'ws:s:w2': 2 }, colorPaths: {} };
	expect(refreshColors(old, { s: viewAt('/srv/b') })).toEqual({
		colors: { 'ws:s:w2': 2 },
		colorPaths: { 'ws:s:w2': '/srv/b' }
	});
});

test('visibleColors hides a plain-space color while its space is in another folder', () => {
	const p = { colors: { 'ws:s:w2': 2, 'repo:rk': 1 }, colorPaths: { 'ws:s:w2': '/home/u/a' } };
	expect(visibleColors(p, { s: viewAt('/home/u/a') })).toBe(p.colors);
	expect(visibleColors(p, {})).toBe(p.colors);
	// cd into a sub folder, or $HOME saved and the id now under it: hidden, prefs untouched.
	expect(visibleColors(p, { s: viewAt('/home/u/a/sub') })).toEqual({ 'repo:rk': 1 });
	const home = { colors: { 'ws:s:w2': 4 }, colorPaths: { 'ws:s:w2': '/home/u' } };
	expect(visibleColors(home, { s: viewAt('/home/u/other') })).toEqual({});
	expect(home.colors).toEqual({ 'ws:s:w2': 4 });
});
