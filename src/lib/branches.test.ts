import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';

vi.mock('./api', () => ({ gitBranch: vi.fn() }));
import * as api from './api';
import { applyBranchChange, branches, loadBranches, missingPaths, syncWatched } from './branches';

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
