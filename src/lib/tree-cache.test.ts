import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { GIT_TTL_MS, GitCache, RootSwitch, TREE_DWELL_MS, TreeCache, UNWATCHED_TTL_MS } from './tree-cache';
import type { FsEntry } from './types';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const entry = (rel: string): FsEntry => ({ name: rel, rel, isDir: false, ignored: false, hidden: false });

/** The FileTree's use of RootSwitch, with call counters for the backend. */
function harness() {
	const now = () => Date.now();
	const tree = new TreeCache(now);
	const git = new GitCache(now);
	const sw = new RootSwitch(tree, git);
	const calls = { listDir: [] as string[], gitStatus: [] as string[] };
	let current = '';
	function show(root: string) {
		if (current) tree.leave(current, false);
		current = root;
		tree.attach(root, false);
		return sw.switchTo(root, false, (need) => {
			if (need.tree) {
				calls.listDir.push(root);
				tree.put(root, false, { '': [entry(`${root}/f`)] });
			}
			if (need.git) {
				calls.gitStatus.push(root);
				git.set(root, {});
			}
		});
	}
	return { show, calls, tree, git };
}

test('10 rapid switches load only the final root, once', () => {
	const h = harness();
	for (let i = 0; i < 10; i++) {
		h.show(`/r${i}`);
		vi.advanceTimersByTime(TREE_DWELL_MS - 50);
	}
	vi.advanceTimersByTime(TREE_DWELL_MS);
	expect(h.calls.listDir).toEqual(['/r9']);
	expect(h.calls.gitStatus).toEqual(['/r9']);
});

test('switching back to a cached root shows it at once and makes no calls', () => {
	const h = harness();
	h.show('/a');
	vi.advanceTimersByTime(TREE_DWELL_MS);
	h.show('/b');
	vi.advanceTimersByTime(TREE_DWELL_MS);
	h.calls.listDir.length = 0;
	h.calls.gitStatus.length = 0;
	vi.advanceTimersByTime(GIT_TTL_MS - 1000 - 2 * TREE_DWELL_MS);
	const v = h.show('/a');
	expect(v.children?.['']?.[0].rel).toBe('/a/f');
	expect(v.marks).toEqual({});
	vi.advanceTimersByTime(TREE_DWELL_MS);
	expect(h.calls).toEqual({ listDir: [], gitStatus: [] });
});

test('stale caches are shown at once and refreshed after the dwell', () => {
	const h = harness();
	h.show('/a');
	vi.advanceTimersByTime(TREE_DWELL_MS);
	h.show('/b');
	vi.advanceTimersByTime(UNWATCHED_TTL_MS + 1);
	h.calls.listDir.length = 0;
	h.calls.gitStatus.length = 0;
	const v = h.show('/a');
	expect(v.children).not.toBeNull();
	vi.advanceTimersByTime(TREE_DWELL_MS);
	expect(h.calls).toEqual({ listDir: ['/a'], gitStatus: ['/a'] });
});

test('the shown root stays trusted; git marks expire and can be invalidated', () => {
	const h = harness();
	h.show('/a');
	vi.advanceTimersByTime(TREE_DWELL_MS);
	vi.advanceTimersByTime(UNWATCHED_TTL_MS * 2);
	expect(h.tree.fresh('/a', false)).toBe(true);
	expect(h.git.fresh('/a')).toBe(false);
	h.git.set('/a', {});
	expect(h.git.fresh('/a')).toBe(true);
	h.git.invalidate('/a');
	expect(h.git.fresh('/a')).toBe(false);
});

test('at most 8 roots are kept', () => {
	const h = harness();
	for (let i = 0; i < 10; i++) {
		h.show(`/r${i}`);
		vi.advanceTimersByTime(TREE_DWELL_MS);
	}
	expect(h.tree.get('/r0', false)).toBeUndefined();
	expect(h.tree.get('/r1', false)).toBeUndefined();
	expect(h.tree.get('/r2', false)).toBeDefined();
	expect(h.git.peek('/r1')).toBeUndefined();
});

test('opening the tree (no previous root) reads without the dwell', () => {
	const tree = new TreeCache();
	const sw = new RootSwitch(tree, new GitCache());
	const fetch = vi.fn();
	sw.switchTo('/a', false, fetch, 0);
	vi.advanceTimersByTime(0);
	expect(fetch).toHaveBeenCalledWith({ tree: true, git: true });
});

test('a late listing for a root no tree shows anymore is not trusted forever', () => {
	const tree = new TreeCache();
	tree.attach('/a', false);
	tree.leave('/a', false);
	tree.put('/a', false, { '': [entry('x')] });
	expect(tree.fresh('/a', false)).toBe(true);
	vi.advanceTimersByTime(UNWATCHED_TTL_MS + 1);
	expect(tree.fresh('/a', false)).toBe(false);
	expect(tree.get('/a', false)).toBeDefined();
});

test('attaching an expired root keeps it untrusted until re-read', () => {
	const tree = new TreeCache();
	tree.put('/a', false, { '': [entry('x')] });
	vi.advanceTimersByTime(UNWATCHED_TTL_MS + 1);
	tree.attach('/a', false);
	expect(tree.fresh('/a', false)).toBe(false);
	tree.put('/a', false, { '': [entry('y')] });
	vi.advanceTimersByTime(UNWATCHED_TTL_MS * 2);
	expect(tree.fresh('/a', false)).toBe(true);
});

test('total cached entries across roots are bounded, oldest root dropped first', () => {
	const tree = new TreeCache(Date.now, 10);
	const list = (n: number) => Array.from({ length: n }, (_, i) => entry(`e${i}`));
	tree.put('/a', false, { '': list(4) });
	tree.put('/b', false, { '': list(4), sub: list(2) });
	expect(tree.fresh('/a', false)).toBe(true); // peek: recency unchanged
	tree.put('/c', false, { '': list(3) });
	expect(tree.get('/a', false)).toBeUndefined();
	expect(tree.get('/b', false)).toBeDefined();
	expect(tree.get('/c', false)).toBeDefined();
	tree.put('/huge', false, { '': list(11) });
	expect(tree.get('/huge', false)).toBeUndefined();
});
