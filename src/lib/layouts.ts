/** Layout tree in herdr's wire shape (snake_case). */
export type LayoutNode =
	| { type: 'pane'; pane_id?: string | null; cwd?: string | null; label?: string | null }
	| { type: 'split'; direction: 'right' | 'down'; ratio: number; first: LayoutNode; second: LayoutNode };

const pane = (): LayoutNode => ({ type: 'pane' });
const split = (
	direction: 'right' | 'down',
	ratio: number,
	first: LayoutNode,
	second: LayoutNode
): LayoutNode => ({ type: 'split', direction, ratio, first, second });

export const PRESETS: readonly { id: string; label: string; build: () => LayoutNode }[] = [
	{ id: 'cols2', label: '2 kolom', build: () => split('right', 0.5, pane(), pane()) },
	{
		id: 'main2',
		label: '1 besar + 2 kecil kanan',
		build: () => split('right', 0.6, pane(), split('down', 0.5, pane(), pane()))
	},
	{
		id: 'cols3',
		label: '3 kolom',
		build: () => split('right', 0.333, pane(), split('right', 0.5, pane(), pane()))
	},
	{
		id: 'grid4',
		label: '2×2',
		build: () =>
			split('down', 0.5, split('right', 0.5, pane(), pane()), split('right', 0.5, pane(), pane()))
	}
];

/** Whether `n` has the shape of a layout tree (a hand-edited saved layout may not). */
export function isLayoutNode(n: unknown): n is LayoutNode {
	if (!n || typeof n !== 'object') return false;
	const o = n as Record<string, unknown>;
	if (o.type === 'pane') return true;
	return (
		o.type === 'split' &&
		(o.direction === 'right' || o.direction === 'down') &&
		typeof o.ratio === 'number' &&
		Number.isFinite(o.ratio) &&
		o.ratio > 0 &&
		o.ratio < 1 &&
		isLayoutNode(o.first) &&
		isLayoutNode(o.second)
	);
}

export function leafCount(n: LayoutNode): number {
	return n.type === 'pane' ? 1 : leafCount(n.first) + leafCount(n.second);
}

/**
 * Leaf i gets `paneIds[i]` (existing panes stay, in tab order); the rest become
 * new panes in `cwd`.
 */
export function fillPanes(root: LayoutNode, paneIds: string[], cwd: string | null): LayoutNode {
	let i = 0;
	const walk = (n: LayoutNode): LayoutNode => {
		if (n.type === 'split') {
			const first = walk(n.first);
			return { ...n, first, second: walk(n.second) };
		}
		const id = paneIds[i++];
		return id !== undefined ? { type: 'pane', pane_id: id } : { type: 'pane', cwd };
	};
	return walk(root);
}

/** The tree with pane ids (and per-pane state) removed, keeping only the shape. */
export function stripPaneIds(root: LayoutNode): LayoutNode {
	if (root.type === 'split') {
		return { ...root, first: stripPaneIds(root.first), second: stripPaneIds(root.second) };
	}
	return { type: 'pane' };
}

/** `result.layout.root` of a `layout.export` answer, or null when it has none. */
export function exportedRoot(result: unknown): LayoutNode | null {
	const root = (result as { layout?: { root?: unknown } } | null)?.layout?.root;
	return root && typeof root === 'object' && 'type' in root ? (root as LayoutNode) : null;
}
