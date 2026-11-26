import { expect, test, vi } from 'vitest';
import { explorerItems } from './palette-explorer';
import { EMPTY_VIEWER, openFile, type ViewerState } from './viewer-state';

const handlers = () => ({ fileSearch: vi.fn(), toggleExplorer: vi.fn(), updateViewer: vi.fn() });

test('no space, no file: only the explorer toggle', () => {
	const items = explorerItems({ hasSpace: false, explorerShown: false, viewer: EMPTY_VIEWER }, handlers());
	expect(items.map((i) => i.title)).toEqual(['Tampilkan explorer']);
	expect(items[0].kind).toBe('action');
});

test('space and open file: file search, toggle, split to the other side', () => {
	const h = handlers();
	const one = openFile(EMPTY_VIEWER, '/r', 'a.ts');
	const items = explorerItems({ hasSpace: true, explorerShown: true, viewer: one }, h);
	expect(items.map((i) => i.title)).toEqual(['Buka file…', 'Sembunyikan explorer', 'Pisah viewer']);
	items[0].run();
	items[1].run();
	expect(h.fileSearch).toHaveBeenCalledOnce();
	expect(h.toggleExplorer).toHaveBeenCalledOnce();
	items[2].run();
	const f = h.updateViewer.mock.calls[0][0] as (s: ViewerState) => ViewerState;
	expect(f(one).groups.length).toBe(2);
});

test('two groups: the split entry switches the direction', () => {
	const h = handlers();
	const two: ViewerState = { ...openFile(openFile(EMPTY_VIEWER, '/r', 'a.ts'), '/r', 'b.ts', 1), split: 'row' };
	const items = explorerItems({ hasSpace: true, explorerShown: true, viewer: two }, h);
	const split = items.find((i) => i.id === 'action:viewerSplit')!;
	expect(split.title).toBe('Pisah viewer atas/bawah');
	split.run();
	const f = h.updateViewer.mock.calls[0][0] as (s: ViewerState) => ViewerState;
	expect(f(two).split).toBe('column');
});
