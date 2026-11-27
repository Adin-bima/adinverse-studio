import { expect, test, vi } from 'vitest';
import { DiagramCache, runDiagrams } from './diagrams';

/** Just enough of an element for runDiagrams. */
class Fake {
	dataset: Record<string, string> = {};
	attrs: Record<string, string> = {};
	children: Fake[] = [];
	text = '';
	classes = new Set<string>();
	classList = { add: (c: string) => this.classes.add(c) };
	id = '';
	constructor(src?: string) {
		if (src !== undefined) this.dataset.src = src;
	}
	get firstElementChild() {
		return this.children[0] ?? null;
	}
	get innerHTML() {
		return this.children.map((c) => `<svg id="${c.id}"></svg>`).join('') || this.text;
	}
	set textContent(t: string) {
		this.text = t;
		this.children = [];
	}
	setAttribute(k: string, v: string) {
		this.attrs[k] = v;
	}
	replaceChildren(...c: Fake[]) {
		this.children = c;
		this.text = '';
	}
	cloneNode() {
		const f = new Fake();
		f.id = this.id;
		return f;
	}
}

let seq = 0;
const fakeRun = vi.fn(async (n: Fake) => {
	if (n.text.includes('bad')) throw new Error('parse error');
	const svg = new Fake();
	svg.id = `m-${++seq}`;
	n.replaceChildren(svg);
	n.setAttribute('data-processed', 'true');
});

const deps = (inUse: string[] = []) => ({ run: fakeRun as never, live: () => true, idInUse: (id: string) => inUse.includes(id) });

test('a diagram source is run once; later nodes with it reuse the SVG', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	const a = new Fake('graph A');
	await runDiagrams([a as never], deps(), cache);
	expect(fakeRun).toHaveBeenCalledTimes(1);
	const b = new Fake('graph A');
	await runDiagrams([b as never], deps(), cache);
	expect(fakeRun).toHaveBeenCalledTimes(1);
	expect(b.children[0].id).toBe(a.children[0].id);
	expect(b.attrs['data-processed']).toBe('true');
});

test('nodes already done are skipped (kept DOM after a patch)', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	const a = new Fake('graph B');
	await runDiagrams([a as never], deps(), cache);
	await runDiagrams([a as never], deps(), cache);
	expect(fakeRun).toHaveBeenCalledTimes(1);
});

test('a cached SVG whose id is on screen elsewhere is run again (no duplicate ids)', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	const a = new Fake('graph C');
	await runDiagrams([a as never], deps(), cache);
	const b = new Fake('graph C');
	await runDiagrams([b as never], deps([a.children[0].id]), cache);
	expect(fakeRun).toHaveBeenCalledTimes(2);
	expect(b.children[0].id).not.toBe(a.children[0].id);
});

test('an invalid diagram shows the error and is not cached', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	const a = new Fake('bad graph');
	await runDiagrams([a as never], deps(), cache);
	expect(a.classes.has('mermaid-err')).toBe(true);
	expect(a.text).toContain('parse error');
	expect(cache.size).toBe(0);
});

test('stops when the view is no longer current', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	await runDiagrams([new Fake('x') as never, new Fake('y') as never], { ...deps(), live: () => false }, cache);
	expect(fakeRun).not.toHaveBeenCalled();
});

test('a node being rendered is claimed so an overlapping pass skips it', async () => {
	fakeRun.mockClear();
	const cache = new DiagramCache(10, 10_000);
	const a = new Fake('graph D');
	let during = '';
	await runDiagrams([a as never], { ...deps(), run: async (n) => { during = (n as unknown as Fake).dataset.diagram; await fakeRun(n as never); } }, cache);
	expect(during).toBe('running');
	expect(a.dataset.diagram).toBe('done');
	await runDiagrams([a as never], deps(), cache);
	expect(fakeRun).toHaveBeenCalledTimes(1);
});
