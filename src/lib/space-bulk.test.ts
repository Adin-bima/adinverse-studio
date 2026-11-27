import { describe, expect, test } from 'vitest';
import { closeBody, dirtyWarning, runSequential, settleLimited, stoppedText, usesBulkMenu } from './space-bulk';

describe('runSequential', () => {
	test('runs in order and stops at the first error', async () => {
		const seen: string[] = [];
		const r = await runSequential(['a', 'b', 'c'], async (x) => {
			seen.push(x);
			if (x === 'b') throw new Error('nope');
		});
		expect(seen).toEqual(['a', 'b']);
		expect(r.done).toBe(1);
		expect(r.failed?.item).toBe('b');
	});
	test('all done', async () => {
		expect(await runSequential([1, 2], async () => {})).toEqual({ done: 2, failed: null });
	});
});

describe('texts', () => {
	test('close body warns about working agents', () => {
		expect(closeBody(2)).toBe('2 agent masih bekerja. Agent di space ini akan berhenti.');
		expect(closeBody(0)).toBe('Space berikut akan ditutup.');
	});
	test('dirty warning names the dirty and unreadable worktrees', () => {
		expect(dirtyWarning([], [])).toBeUndefined();
		expect(dirtyWarning(['a', 'b'], [])).toBe(
			'Ada perubahan yang belum di-commit di: a, b. Perubahan itu akan hilang.'
		);
		expect(dirtyWarning([], ['c'])).toBe('Status git tidak bisa dibaca: c.');
	});
	test('stopped text', () => {
		expect(stoppedText(1, 3, 'b', 'gagal')).toBe('1 dari 3 selesai. Berhenti di b: gagal');
	});
});

describe('usesBulkMenu', () => {
	test('a single selected item gets the normal menu', () => {
		expect(usesBulkMenu(['a'], 'a')).toBe(false);
		expect(usesBulkMenu(['a', 'b'], 'a')).toBe(true);
		expect(usesBulkMenu(['a', 'b'], 'c')).toBe(false);
		expect(usesBulkMenu([], 'a')).toBe(false);
	});
});

describe('settleLimited', () => {
	test('caps concurrency and keeps order and failures', async () => {
		let active = 0;
		let peak = 0;
		const res = await settleLimited([1, 2, 3, 4, 5, 6, 7], 3, async (n) => {
			active++;
			peak = Math.max(peak, active);
			await new Promise((r) => setTimeout(r, 2));
			active--;
			if (n === 4) throw new Error('x');
			return n * 2;
		});
		expect(peak).toBe(3);
		expect(res.map((r) => (r.status === 'fulfilled' ? r.value : 'err'))).toEqual([2, 4, 6, 'err', 10, 12, 14]);
		expect(await settleLimited([], 4, async () => 1)).toEqual([]);
	});
});
