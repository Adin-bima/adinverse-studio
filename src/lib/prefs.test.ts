import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

const saved: unknown[] = [];
const order: string[] = [];
const smooth: boolean[] = [];
vi.mock('./api', () => ({
	savePersisted: vi.fn(async (p: unknown) => {
		saved.push(p);
		order.push('save');
		return null;
	}),
	setSmoothScroll: vi.fn(async (v: boolean) => {
		smooth.push(v);
		return null;
	}),
	setActiveSession: vi.fn(async () => null),
	detach: vi.fn(async () => null),
	appRestart: vi.fn(async () => {
		order.push('restart');
		return null;
	})
}));

import { isLinux } from './settings';
import { defaultPrefs, flushPersist, markFavoriteDone, prefs, restartApp, restore, terminalMinPref, updatePrefs } from './stores';

describe('updatePrefs', () => {
	beforeEach(() => {
		vi.useFakeTimers();
		saved.length = 0;
	});
	afterEach(() => vi.useRealTimers());

	it('pushes the smooth scroll pref to the backend on Linux when it changes', () => {
		smooth.length = 0;
		updatePrefs({ smoothScroll: true });
		updatePrefs({ mirrored: true });
		expect(smooth).toEqual(isLinux() ? [true] : []);
	});

	it('does not save before restore, then merges and saves once per burst', () => {
		updatePrefs({ mirrored: true });
		vi.advanceTimersByTime(1000);
		expect(saved).toEqual([]);

		const old = { openTabs: ['a'], active: 'a', collapsed: {}, sidebarWidth: 300, sidebarOpen: true };
		restore(old as never, [{ name: 'a', status: 'running', dir: '', socket: '' }]);
		vi.advanceTimersByTime(1000);
		saved.length = 0;
		expect(get(prefs).favoriteSpaces).toEqual([]);
		expect(get(prefs).sidebarWidth).toBe(300);

		updatePrefs({ mirrored: true });
		updatePrefs({ colors: { 'repo:k': 3 } });
		vi.advanceTimersByTime(299);
		expect(saved).toEqual([]);
		vi.advanceTimersByTime(1);
		expect(saved).toHaveLength(1);
		expect(saved[0]).toMatchObject({ mirrored: true, colors: { 'repo:k': 3 }, openTabs: ['a'] });
	});

	it('restore drops a saved terminalMinimized (viewer tabs are not persisted)', () => {
		restore({ openTabs: [], active: null, terminalMinimized: true } as never, []);
		expect(get(prefs).terminalMinimized).toBe(false);
		expect(get(terminalMinPref)).toBe(false);
	});

	it('flushPersist saves a pending update now', () => {
		updatePrefs({ layouts: [{ name: 'x', root: {} }] });
		flushPersist();
		expect(saved).toHaveLength(1);
		vi.advanceTimersByTime(1000);
		expect(saved).toHaveLength(1);
		expect(Object.keys(defaultPrefs())).toContain('seen');
	});

	it('restartApp writes a pending save before restarting', async () => {
		order.length = 0;
		updatePrefs({ mirrored: false });
		await restartApp();
		expect(order).toEqual(['save', 'restart']);
		order.length = 0;
		await restartApp();
		expect(order).toEqual(['restart']);
	});
});

describe('markFavoriteDone', () => {
	beforeEach(() => {
		vi.useFakeTimers();
		saved.length = 0;
	});
	afterEach(() => vi.useRealTimers());

	it('marks the favorite done and saves at once, so a status check right after sees it', () => {
		const fav = { session: 's', workspaceId: 'w', label: 'K', path: '/r/wt' };
		restore({ ...defaultPrefs(), favoriteSpaces: [fav] } as never, []);
		vi.advanceTimersByTime(1000);
		saved.length = 0;
		markFavoriteDone('s', 'w');
		expect(saved).toHaveLength(1);
		expect(saved[0]).toMatchObject({ favoriteSpaces: [{ ...fav, done: true }] });
	});

	it('does nothing for an unknown favorite', () => {
		restore({ ...defaultPrefs(), favoriteSpaces: [] } as never, []);
		vi.advanceTimersByTime(1000);
		saved.length = 0;
		markFavoriteDone('s', 'w');
		vi.advanceTimersByTime(1000);
		expect(saved).toEqual([]);
	});
});
