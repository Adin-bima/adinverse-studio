import { expect, test } from 'vitest';
import type { SessionInfo } from './api';
import {
	autoOpenSessions,
	favoriteIds,
	favoriteRows,
	isDoneFav,
	isLockedFav,
	isLockedSpaceId,
	pruneFavorites,
	refreshLabels,
	setFavDone,
	sortSessionsForPanel,
	toggleFavorite
} from './favorites';
import type { SessionView, Workspace } from './types';

const ws = (id: string, label = id): Workspace => ({
	id, number: 1, label, agentStatus: 'working', activeTabId: `${id}:t`, focused: false, worktree: null
});
const viewWith = (...w: Workspace[]) => ({ workspaces: w }) as unknown as SessionView;
const s = (name: string): SessionInfo => ({ name, status: 'running', dir: '/d', socket: '/s' });

test('closed space drops out of favorites; unopened session is dimmed', () => {
	const favs = [
		{ session: 'a', workspaceId: 'w1', label: 'one' },
		{ session: 'a', workspaceId: 'gone', label: 'x' },
		{ session: 'b', workspaceId: 'w9', label: 'nine' }
	];
	const rows = favoriteRows(favs, { a: viewWith(ws('w1')) }, ['a']);
	expect(rows.map((r) => [r.workspaceId, r.open])).toEqual([['w1', true], ['w9', false]]);
	expect(rows[0].status).toBe('working');
	expect(rows[1].status).toBeNull();
	expect(pruneFavorites(favs, { a: viewWith(ws('w1')) }).map((f) => f.workspaceId)).toEqual(['w1', 'w9']);
});

test('prune returns the same array when nothing is gone', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'one' }];
	expect(pruneFavorites(favs, { a: viewWith(ws('w1')) })).toBe(favs);
	expect(pruneFavorites(favs, {})).toBe(favs);
});

test('refreshLabels updates a renamed favorite and keeps the array otherwise', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'old' }];
	expect(refreshLabels(favs, { a: viewWith(ws('w1', 'new')) })[0].label).toBe('new');
	expect(refreshLabels(favs, { a: viewWith(ws('w1', 'old')) })).toBe(favs);
});

test('toggleFavorite adds then removes', () => {
	const on = toggleFavorite([], 'a', ws('w1', 'one'));
	expect(on).toEqual([{ session: 'a', workspaceId: 'w1', label: 'one' }]);
	expect(toggleFavorite(on, 'a', ws('w1'))).toEqual([]);
});

test('favorite sessions on top and auto-open only favorites flagged and not open', () => {
	expect(sortSessionsForPanel([s('x'), s('y')], [{ name: 'y', autoOpen: false }]).map((v) => v.name)).toEqual(['y', 'x']);
	expect(
		autoOpenSessions([{ name: 'y', autoOpen: true }, { name: 'z', autoOpen: true }], [s('y'), s('z')], ['z'])
	).toEqual(['y']);
});

const paneIn = (wsId: string, cwd: string) => ({
	id: `${wsId}:p`, tabId: `${wsId}:t`, workspaceId: wsId, agent: null, agentStatus: 'unknown',
	title: null, label: null, focused: true, cwd, stateChangeSeq: 0
});
const viewAt = (w: Workspace[], panes: ReturnType<typeof paneIn>[]) =>
	({ workspaces: w, panes, focusedPaneId: null }) as unknown as SessionView;

test('a reused space id with another folder hides the favorite but keeps it', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'proj', path: '/home/u/proj' }];
	// After a herdr restart, w1 is another space in another folder.
	const reused = { a: viewAt([ws('w1', 'other')], [paneIn('w1', '/srv/other')]) };
	expect(refreshLabels(favs, reused)).toBe(favs);
	expect(pruneFavorites(favs, reused)).toBe(favs);
	expect(favoriteRows(favs, reused, ['a'])).toEqual([]);
	expect(favoriteIds(favs, 'a', reused.a)).toEqual(new Set());
	// Same folder: shown and relabelled.
	const same = { a: viewAt([ws('w1', 'renamed')], [paneIn('w1', '/home/u/proj')]) };
	expect(pruneFavorites(favs, same)).toBe(favs);
	expect(refreshLabels(favs, same)[0]).toEqual({ ...favs[0], label: 'renamed' });
	expect(favoriteIds(favs, 'a', same.a)).toEqual(new Set(['w1']));
});

test('a single-pane space that cds into a sub folder keeps its favorite, hidden until it returns', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'proj', path: '/home/u/proj' }];
	const sub = { a: viewAt([ws('w1', 'proj')], [paneIn('w1', '/home/u/proj/src')]) };
	expect(pruneFavorites(favs, sub)).toBe(favs);
	expect(refreshLabels(favs, sub)).toBe(favs);
	expect(favoriteRows(favs, sub, ['a'])).toEqual([]);
	expect(favoriteIds(favs, 'a', sub.a).size).toBe(0);
	const back = { a: viewAt([ws('w1', 'proj')], [paneIn('w1', '/home/u/proj')]) };
	expect(pruneFavorites(favs, back)).toBe(favs);
	expect(favoriteRows(favs, back, ['a']).map((r) => r.workspaceId)).toEqual(['w1']);
});

test('a favorite saved at $HOME is not shown for a space now under $HOME, and is kept', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'home', path: '/home/u' }];
	const reused = { a: viewAt([ws('w1', 'proj')], [paneIn('w1', '/home/u/proj')]) };
	expect(refreshLabels(favs, reused)).toBe(favs);
	expect(pruneFavorites(favs, reused)).toBe(favs);
	expect(favoriteRows(favs, reused, ['a'])).toEqual([]);
	const still = { a: viewAt([ws('w1', 'home2')], [paneIn('w1', '/home/u')]) };
	expect(refreshLabels(favs, still)[0]).toEqual({ ...favs[0], label: 'home2' });
});

test('favoriting a space whose hidden favorite has the same id replaces it with the current folder', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'proj', path: '/home/u/proj' }];
	const v = viewAt([ws('w1', 'proj')], [paneIn('w1', '/home/u/proj/src')]);
	const on = toggleFavorite(favs, 'a', v.workspaces[0], '/home/u/proj/src', v);
	expect(on).toEqual([{ session: 'a', workspaceId: 'w1', label: 'proj', path: '/home/u/proj/src' }]);
	expect(toggleFavorite(on, 'a', v.workspaces[0], '/home/u/proj/src', v)).toEqual([]);
});

test('unopened sessions list each favorite once', () => {
	const favs = [
		{ session: 'b', workspaceId: 'w1', label: 'x', path: '/x' },
		{ session: 'b', workspaceId: 'w1', label: 'y', path: '/y' }
	];
	expect(favoriteRows(favs, {}, []).length).toBe(1);
});

test('a checkout favorite must match its checkout path exactly', () => {
	const wt = (path: string): Workspace => ({
		...ws('w1'),
		worktree: { checkoutPath: path, isLinkedWorktree: true, repoKey: 'k', repoName: 'k', repoRoot: '/r' }
	});
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'w1', path: '/r/wt' }];
	expect(pruneFavorites(favs, { a: viewAt([wt('/r/wt')], []) })).toBe(favs);
	expect(pruneFavorites(favs, { a: viewAt([wt('/r/other')], []) })).toEqual([]);
});

test('an old favorite without a path is kept and gets the path on first match', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'w1' }];
	const v = { a: viewAt([ws('w1')], [paneIn('w1', '/home/u/proj')]) };
	expect(pruneFavorites(favs, v)).toBe(favs);
	expect(refreshLabels(favs, v)).toEqual([{ ...favs[0], path: '/home/u/proj' }]);
});

test('toggleFavorite stores the folder when given', () => {
	expect(toggleFavorite([], 'a', ws('w1', 'one'), '/p')).toEqual([
		{ session: 'a', workspaceId: 'w1', label: 'one', path: '/p' }
	]);
});

test('setFavDone sets and clears done, same array when unchanged', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'one' }];
	const done = setFavDone(favs, 'a', 'w1', true);
	expect(done[0].done).toBe(true);
	expect(setFavDone(done, 'a', 'w1', true)).toBe(done);
	const back = setFavDone(done, 'a', 'w1', false);
	expect('done' in back[0]).toBe(false);
	expect(setFavDone(favs, 'a', 'nope', true)).toBe(favs);
});

test('isLockedFav and isDoneFav follow the matching favorite', () => {
	const v = viewWith(ws('w1'), ws('w2'), ws('w3'));
	const favs = [
		{ session: 'a', workspaceId: 'w1', label: 'one' },
		{ session: 'a', workspaceId: 'w2', label: 'two', done: true }
	];
	expect(isLockedFav(favs, 'a', v, ws('w1'))).toBe(true);
	expect(isLockedFav(favs, 'a', v, ws('w2'))).toBe(false);
	expect(isLockedFav(favs, 'a', v, ws('w3'))).toBe(false);
	expect(isLockedFav(favs, 'b', v, ws('w1'))).toBe(false);
	expect(isDoneFav(favs, 'a', v, ws('w1'))).toBe(false);
	expect(isDoneFav(favs, 'a', v, ws('w2'))).toBe(true);
	expect(isDoneFav(favs, 'a', v, ws('w3'))).toBeNull();
});

test('toggleFavorite drops done: favoriting again locks again', () => {
	const v = viewWith(ws('w1'));
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'one', done: true }];
	const off = toggleFavorite(favs, 'a', ws('w1'), null, v);
	expect(off).toEqual([]);
	const on = toggleFavorite(off, 'a', ws('w1'), null, v);
	expect(on[0].done).toBeUndefined();
	expect(isLockedFav(on, 'a', v, ws('w1'))).toBe(true);
});

test('favoriteRows carries done', () => {
	const favs = [
		{ session: 'a', workspaceId: 'w1', label: 'one', done: true },
		{ session: 'a', workspaceId: 'w2', label: 'two' }
	];
	const rows = favoriteRows(favs, { a: viewWith(ws('w1'), ws('w2')) }, ['a']);
	expect(rows.map((r) => r.done)).toEqual([true, false]);
});

test('isLockedSpaceId locks by id when the session view is not loaded', () => {
	const favs = [{ session: 'a', workspaceId: 'w1', label: 'K' }];
	expect(isLockedSpaceId(favs, 'a', undefined, 'w1')).toBe(true);
	expect(isLockedSpaceId([{ ...favs[0], done: true }], 'a', undefined, 'w1')).toBe(false);
	expect(isLockedSpaceId(favs, 'a', undefined, 'w2')).toBe(false);
});
