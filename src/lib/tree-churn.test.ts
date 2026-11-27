import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { DirRefresher, expandTargets, isTempName, sameListing, sameMarks, TEMP_SETTLE_MS, TempFilter, Trailing } from './tree-churn';
import type { FsEntry } from './types';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const file = (name: string, dir = ''): FsEntry => ({ name, rel: dir ? `${dir}/${name}` : name, isDir: false, ignored: false, hidden: name.startsWith('.') });

test('temp names from editors and atomic writes', () => {
	for (const n of ['a.tmp', 'a.ts.tmp.1234.1700000000', '.a.ts.swp', '.a.swo', 'a~', '.#a.ts', '#a#', 'x.part', '.goutputstream-AB12', '4913'])
		expect(isTempName(n), n).toBe(true);
	for (const n of ['a.ts', 'tmp', 'temp.md', 'README', '.gitignore', 'a.swift', 'notes.tmpl']) expect(isTempName(n), n).toBe(false);
});

test('listings and marks compare by what is shown', () => {
	expect(sameListing([file('a'), file('b')], [file('a'), file('b')])).toBe(true);
	expect(sameListing([file('a')], [file('a'), file('b')])).toBe(false);
	expect(sameListing(undefined, [])).toBe(false);
	expect(sameListing([file('a')], [{ ...file('a'), isDir: true }])).toBe(false);
	expect(sameMarks({ a: 'M' }, { a: 'M' })).toBe(true);
	expect(sameMarks({ a: 'M' }, { a: 'A' })).toBe(false);
	expect(sameMarks({ a: 'M' }, {})).toBe(false);
});

test('a temp file is shown only once it stayed; removals and real files show at once', () => {
	const f = new TempFilter();
	expect(f.apply('', [file('a.ts'), file('a.ts.tmp.1')]).list.map((e) => e.name)).toEqual(['a.ts']);
	vi.advanceTimersByTime(TEMP_SETTLE_MS);
	expect(f.apply('', [file('a.ts'), file('a.ts.tmp.1')]).list.map((e) => e.name)).toEqual(['a.ts', 'a.ts.tmp.1']);
	expect(f.apply('', [file('b.ts')]).list.map((e) => e.name)).toEqual(['b.ts']);
	// Gone and back: starts over.
	expect(f.apply('', [file('a.ts.tmp.1')]).held).toBe(TEMP_SETTLE_MS);
});

test('trailing runs once per burst, no later than maxWait', () => {
	const fn = vi.fn();
	const t = new Trailing(250, 1000, fn);
	for (let i = 0; i < 100; i++) {
		t.request('a');
		vi.advanceTimersByTime(20);
	}
	// 2 s of steady events: forced runs every 1 s; the last one covers the final request.
	expect(fn.mock.calls.length).toBe(2);
	vi.advanceTimersByTime(250);
	expect(fn.mock.calls.length).toBe(2);
	t.request('a');
	vi.advanceTimersByTime(249);
	expect(fn.mock.calls.length).toBe(2);
	vi.advanceTimersByTime(1);
	expect(fn.mock.calls.length).toBe(3);
	t.request('b');
	vi.advanceTimersByTime(250);
	expect(fn).toHaveBeenLastCalledWith('b');
});

test('storm: 200 create/delete events over 2 s -> few reloads, no temp row ever shown', async () => {
	// An agent rewriting files atomically: temp file appears, is renamed over the target.
	const disk = new Set(['a.ts', 'b.ts', 'README.md']);
	let reads = 0;
	let commits = 0;
	let tempShown = 0;
	const shown: Record<string, FsEntry[]> = {};
	const r = new DirRefresher({
		read: async () => {
			reads++;
			return [...disk].sort().map((n) => file(n));
		},
		current: (rel) => shown[rel],
		commit: (rel, list) => {
			commits++;
			if (list.some((e) => isTempName(e.name))) tempShown++;
			shown[rel] = list;
		},
		failed: () => {}
	});
	await r.load('');
	reads = 0;
	commits = 0;
	for (let i = 0; i < 100; i++) {
		const tmp = `${i % 2 ? 'a' : 'b'}.ts.tmp.${i}`;
		disk.add(tmp);
		r.changed('');
		await vi.advanceTimersByTimeAsync(10);
		disk.delete(tmp);
		r.changed('');
		await vi.advanceTimersByTimeAsync(10);
	}
	await vi.advanceTimersByTimeAsync(2000);
	expect(reads).toBeLessThanOrEqual(8);
	expect(tempShown).toBe(0);
	expect(commits).toBe(0); // the visible rows never changed
	expect(shown[''].map((e) => e.name)).toEqual(['README.md', 'a.ts', 'b.ts']);
	r.cancel();
});

function fakeTree(disk: Set<string>) {
	const shown: Record<string, FsEntry[]> = {};
	let reads = 0;
	const r = new DirRefresher({
		read: async () => {
			reads++;
			return [...disk].sort().map((n) => file(n));
		},
		current: (rel) => shown[rel],
		commit: (rel, list) => (shown[rel] = list),
		failed: () => {}
	});
	return { r, shown, reads: () => reads };
}

test('an existing temp-named file shows at once on open and after a reload', async () => {
	const disk = new Set(['a.ts', 'foo~']);
	const t = fakeTree(disk);
	await t.r.load('');
	expect(t.shown[''].map((e) => e.name)).toEqual(['a.ts', 'foo~']);
	// Reload / new generation: a fresh refresher.
	const t2 = fakeTree(disk);
	await t2.r.load('');
	expect(t2.shown[''].map((e) => e.name)).toEqual(['a.ts', 'foo~']);
	// A watcher reload keeps it; a new temp file after open is still held back.
	disk.add('b.ts.tmp.1');
	t2.r.changed('');
	await vi.advanceTimersByTimeAsync(300);
	expect(t2.shown[''].map((e) => e.name)).toEqual(['a.ts', 'foo~']);
	await vi.advanceTimersByTimeAsync(1000);
	expect(t2.shown[''].map((e) => e.name)).toEqual(['a.ts', 'b.ts.tmp.1', 'foo~']);
	t2.r.cancel();
});

test('cancel clears pending hold re-reads', async () => {
	const disk = new Set(['a.ts']);
	const t = fakeTree(disk);
	await t.r.load('');
	disk.add('x.tmp');
	t.r.changed('');
	await vi.advanceTimersByTimeAsync(300); // watcher read done, hold timer pending
	const before = t.reads();
	t.r.cancel();
	expect(vi.getTimerCount()).toBe(0);
	await vi.advanceTimersByTimeAsync(2000);
	expect(t.reads()).toBe(before);
});

test('expanding a folder re-reads it and its expanded descendants', () => {
	expect(expandTargets('src', ['src/lib', 'src/lib/x', 'srcx', 'docs'])).toEqual(['src', 'src/lib', 'src/lib/x']);
	expect(expandTargets('docs', [])).toEqual(['docs']);
});
