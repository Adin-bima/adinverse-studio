import { expect, test } from 'vitest';
import { layoutEntries, removeLayout, upsertLayout } from './layout-actions';
import { PRESETS } from './layouts';

test('presets with fewer leaves than panes are disabled with a note', () => {
	const e = layoutEntries(3, [{ name: 'dua', root: PRESETS[0].build() }]);
	expect(e.presets.map((p) => p.disabled)).toEqual([true, false, false, false]);
	expect(e.presets[0].label).toContain('tab punya 3 pane');
	expect(e.saved[0]).toMatchObject({ name: 'dua', disabled: true });
	expect(layoutEntries(1, []).presets.every((p) => !p.disabled)).toBe(true);
});

test('upsert replaces by name, remove drops', () => {
	const a = { name: 'a', root: 1 };
	const out = upsertLayout([a, { name: 'b', root: 2 }], { name: 'a', root: 3 });
	expect(out).toEqual([{ name: 'a', root: 3 }, { name: 'b', root: 2 }]);
	expect(removeLayout(out, 'a')).toEqual([{ name: 'b', root: 2 }]);
});

test('a malformed saved layout is disabled with a note and does not throw', () => {
	const bad = [
		{ name: 'null', root: null },
		{ name: 'num', root: 5 },
		{ name: 'half', root: { type: 'split', direction: 'right', ratio: 0.5, first: { type: 'pane' } } },
		{ name: 'ratio', root: { type: 'split', direction: 'right', ratio: 1.5, first: { type: 'pane' }, second: { type: 'pane' } } },
		{ name: 'nan', root: { type: 'split', direction: 'down', ratio: NaN, first: { type: 'pane' }, second: { type: 'pane' } } }
	];
	const e = layoutEntries(1, [...bad, { name: 'ok', root: PRESETS[0].build() }]);
	expect(e.saved.map((s) => s.disabled)).toEqual([true, true, true, true, true, false]);
	expect(e.saved[0].label).toContain('layout rusak');
});
