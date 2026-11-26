import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

const saved: unknown[] = [];
vi.mock('./api', () => ({
	savePersisted: vi.fn(async (p: unknown) => {
		saved.push(p);
		return null;
	}),
	setActiveSession: vi.fn(async () => null),
	detach: vi.fn(async () => null)
}));

import { defaultPrefs, flushPersist, prefs, restore, updatePrefs } from './stores';

describe('updatePrefs', () => {
	beforeEach(() => {
		vi.useFakeTimers();
		saved.length = 0;
	});
	afterEach(() => vi.useRealTimers());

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

	it('flushPersist saves a pending update now', () => {
		updatePrefs({ layouts: [{ name: 'x', root: {} }] });
		flushPersist();
		expect(saved).toHaveLength(1);
		vi.advanceTimersByTime(1000);
		expect(saved).toHaveLength(1);
		expect(Object.keys(defaultPrefs())).toContain('seen');
	});
});
