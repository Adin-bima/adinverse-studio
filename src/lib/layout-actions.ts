import { fillPanes, isLayoutNode, leafCount, PRESETS, type LayoutNode } from './layouts';
import type { LayoutMenuEntries } from './menus';
import type { SavedLayout } from './api';
import type { Pane } from './types';

const paneNote = (n: number) => `tab punya ${n} pane`;

/**
 * Layout submenu entries for a tab with `paneCount` panes. A layout with fewer
 * leaves than panes is disabled, so applying never closes a pane silently.
 */
export function layoutEntries(paneCount: number, saved: SavedLayout[]): LayoutMenuEntries {
	return {
		presets: PRESETS.map((p) => {
			const off = leafCount(p.build()) < paneCount;
			return { id: p.id, label: off ? `${p.label} (${paneNote(paneCount)})` : p.label, disabled: off };
		}),
		saved: saved.map((l) => {
			if (!isLayoutNode(l.root)) {
				return { name: l.name, label: `${l.name} (layout rusak)`, disabled: true };
			}
			const off = leafCount(l.root) < paneCount;
			return { name: l.name, label: off ? `${l.name} (${paneNote(paneCount)})` : l.name, disabled: off };
		})
	};
}

/** Adds the layout, or replaces the one with the same name in place. */
export function upsertLayout(list: SavedLayout[], layout: SavedLayout): SavedLayout[] {
	return list.some((l) => l.name === layout.name)
		? list.map((l) => (l.name === layout.name ? layout : l))
		: [...list, layout];
}

export const removeLayout = (list: SavedLayout[], name: string): SavedLayout[] =>
	list.filter((l) => l.name !== name);

/**
 * `layout.apply` params for `pane`'s tab: existing panes keep their place in tab order,
 * extra leaves open new panes in the pane's folder.
 */
export function layoutApplyParams(panes: Pane[], pane: Pane, tree: LayoutNode): Record<string, unknown> {
	const ids = panes.filter((p) => p.tabId === pane.tabId).map((p) => p.id);
	return {
		workspace_id: pane.workspaceId,
		tab_id: pane.tabId,
		root: fillPanes(tree, ids, pane.cwd),
		focus: true
	};
}
