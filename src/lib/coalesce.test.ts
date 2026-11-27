import { expect, test } from 'vitest';
import { coalesced } from './coalesce';

function gate() {
	let open!: () => void;
	const p = new Promise<void>((r) => (open = r));
	return { p, open };
}

test('one run at a time; requests during a run collapse into one more run', async () => {
	const gates = [gate(), gate()];
	let calls = 0;
	let active = 0;
	let maxActive = 0;
	const run = coalesced(async () => {
		const g = gates[calls++];
		active++;
		maxActive = Math.max(maxActive, active);
		await g?.p;
		active--;
	});
	const first = run();
	void run();
	void run();
	void run();
	expect(calls).toBe(1);
	gates[0].open();
	await Promise.resolve();
	await new Promise((r) => setTimeout(r, 0));
	expect(calls).toBe(2);
	gates[1].open();
	await first;
	await new Promise((r) => setTimeout(r, 0));
	expect(calls).toBe(2);
	expect(maxActive).toBe(1);
});

test('the promise of a request settles once the work it asked for is done', async () => {
	const seen: number[] = [];
	let n = 0;
	const run = coalesced(async () => {
		seen.push(++n);
		await new Promise((r) => setTimeout(r, 1));
	});
	const a = run();
	const b = run();
	await b;
	expect(seen).toEqual([1, 2]);
	await a;
});

test('a failing run does not stop later requests', async () => {
	let n = 0;
	const run = coalesced(async () => {
		if (++n === 1) throw new Error('x');
	});
	await run();
	await run();
	expect(n).toBe(2);
});

test('a burst of change events through the file handler costs at most two loads', async () => {
	const { fileChangeHandler } = await import('./coalesce');
	let loads = 0;
	let active = 0;
	let maxActive = 0;
	const reload = coalesced(async () => {
		loads++;
		active++;
		maxActive = Math.max(maxActive, active);
		await new Promise((r) => setTimeout(r, 5));
		active--;
	});
	let removed = 0;
	const onEvent = fileChangeHandler('/r', 'a.md', { removed: () => removed++, changed: () => void reload() });
	for (let i = 0; i < 50; i++) onEvent({ root: '/r', rel: 'a.md', kind: 'modified' });
	onEvent({ root: '/r', rel: 'other.md', kind: 'modified' });
	onEvent({ root: '/x', rel: 'a.md', kind: 'modified' });
	onEvent({ root: '/r', rel: 'a.md', kind: 'removed' });
	await reload();
	expect(loads).toBe(2);
	expect(maxActive).toBe(1);
	expect(removed).toBe(1);
});
