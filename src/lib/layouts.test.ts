import { describe, expect, test } from 'vitest';
import {
	exportedRoot,
	fillPanes,
	leafCount,
	PRESETS,
	stripPaneIds,
	type LayoutNode
} from './layouts';

type Leaf = Extract<LayoutNode, { type: 'pane' }>;
const leaves = (n: LayoutNode): Leaf[] =>
	n.type === 'pane' ? [n] : [...leaves(n.first), ...leaves(n.second)];

describe('layouts', () => {
	test('presets have the right leaf counts', () => {
		expect(PRESETS.map((p) => [p.id, leafCount(p.build())])).toEqual([
			['cols2', 2],
			['main2', 3],
			['cols3', 3],
			['grid4', 4]
		]);
	});

	test('fill keeps existing panes in order and adds new ones with cwd', () => {
		const r = fillPanes(PRESETS[3].build(), ['p1', 'p2'], '/w');
		expect(leaves(r).map((l) => l.pane_id ?? `new:${l.cwd}`)).toEqual([
			'p1',
			'p2',
			'new:/w',
			'new:/w'
		]);
	});

	test('strip removes pane ids recursively', () => {
		expect(
			JSON.stringify(stripPaneIds(fillPanes(PRESETS[0].build(), ['a', 'b'], null)))
		).not.toContain('pane_id":"');
	});

	test('exportedRoot reads result.layout.root', () => {
		const root = PRESETS[0].build();
		expect(exportedRoot({ type: 'layout', layout: { root } })).toBe(root);
		expect(exportedRoot({})).toBeNull();
	});
});
