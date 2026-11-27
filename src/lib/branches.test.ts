import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';

vi.mock('./api', () => ({ gitBranch: vi.fn() }));
import * as api from './api';
import { applyBranchChange, branches, FOCUS_DWELL_MS, FOCUS_FRESH_MS, focusRefresher, loadBranches, missingPaths, syncWatched } from './branches';

beforeEach(() => branches.set({}));

test('missingPaths skips known and duplicate paths', () => {
	expect(missingPaths(['/a', '/b', '/a'], { '/b': null })).toEqual(['/a']);
});

test('loadBranches asks at most 8 at a time and only once per path', async () => {
	let running = 0;
	let peak = 0;
	vi.mocked(api.gitBranch).mockImplementation(async (p) => {
		running++;
		peak = Math.max(peak, running);
		await new Promise((r) => setTimeout(r, 1));
		running--;
		return `b-${p}`;
	});
	const paths = Array.from({ length: 20 }, (_, i) => `/p${i}`);
	await loadBranches(paths);
	expect(peak).toBeLessThanOrEqual(8);
	expect(Object.keys(get(branches))).toHaveLength(20);
	vi.mocked(api.gitBranch).mockClear();
	await loadBranches(paths);
	expect(api.gitBranch).not.toHaveBeenCalled();
});

test('syncWatched drops unwatched paths; a failed read is retried next time', async () => {
	branches.set({ '/old': 'x', '/keep': 'y' });
	vi.mocked(api.gitBranch).mockRejectedValueOnce('slow').mockResolvedValue('main');
	await syncWatched(['/keep', '/new']);
	expect(get(branches)).toEqual({ '/keep': 'y' });
	await syncWatched(['/keep', '/new']);
	expect(get(branches)).toEqual({ '/keep': 'y', '/new': 'main' });
});

test('a read that resolves after its path left the watch set is dropped', async () => {
	let release: (b: string) => void = () => {};
	vi.mocked(api.gitBranch).mockImplementationOnce(() => new Promise<string>((r) => (release = r)));
	const pending = syncWatched(['/gone']);
	await syncWatched(['/other-only']);
	release('late');
	await pending;
	expect(get(branches)['/gone']).toBeUndefined();
});

test('branch-changed updates one path', async () => {
	applyBranchChange('/a', 'x');
	expect(get(branches)).toEqual({ '/a': 'x' });
	const before = get(branches);
	applyBranchChange('/a', 'x');
	expect(get(branches)).toBe(before);
});

test('focus refresh waits for the dwell, reads only the final path, skips fresh values', async () => {
	vi.useFakeTimers();
	try {
		vi.mocked(api.gitBranch).mockReset().mockResolvedValue('main');
		syncWatched([]);
		const f = focusRefresher();
		for (let i = 0; i < 10; i++) f.focus(`/f${i}`);
		await vi.advanceTimersByTimeAsync(FOCUS_DWELL_MS);
		expect(vi.mocked(api.gitBranch).mock.calls.map((c) => c[0])).toEqual(['/f9']);
		vi.mocked(api.gitBranch).mockClear();
		applyBranchChange('/w', 'dev');
		f.focus('/w');
		await vi.advanceTimersByTimeAsync(FOCUS_DWELL_MS);
		expect(api.gitBranch).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(FOCUS_FRESH_MS);
		f.focus('/w');
		await vi.advanceTimersByTimeAsync(FOCUS_DWELL_MS);
		expect(api.gitBranch).toHaveBeenCalledWith('/w');
		f.cancel();
	} finally {
		vi.useRealTimers();
	}
});
