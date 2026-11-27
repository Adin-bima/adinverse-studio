/**
 * Multi-select of space items, file-manager style (spec point 29). Pure: the sidebar
 * keeps one `Selection` and passes each group's visible order in.
 */

/** Selected ids live in one group (`group` = its key; "" is "Space lain"). */
export type Selection = {
	group: string | null;
	ids: string[];
	/** Start of a Shift range. */
	anchor: string | null;
	/** Moving end of a Shift range (the item last added). */
	cursor: string | null;
};

export const NO_SELECTION: Selection = { group: null, ids: [], anchor: null, cursor: null };

export type ClickMode = 'plain' | 'toggle' | 'range';

type Mods = { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean };

/** `Ctrl+click` (`Cmd+click` on macOS) toggles, `Shift+click` takes a range, else plain. */
export function clickMode(e: Mods, mac: boolean): ClickMode {
	if (mac ? e.metaKey : e.ctrlKey) return 'toggle';
	if (e.shiftKey) return 'range';
	return 'plain';
}

const only = (group: string, id: string): Selection => ({ group, ids: [id], anchor: id, cursor: id });

export function toggleSelect(sel: Selection, group: string, id: string): Selection {
	if (sel.group !== group) return only(group, id);
	const has = sel.ids.includes(id);
	const ids = has ? sel.ids.filter((x) => x !== id) : [...sel.ids, id];
	if (ids.length === 0) return NO_SELECTION;
	return { group, ids, anchor: id, cursor: id };
}

/**
 * The items from the anchor to `id` in `order` (the group as shown). Without an anchor
 * in this group, `fallback` (the current space, when in the group) starts the range.
 */
export function rangeSelect(
	sel: Selection,
	group: string,
	order: string[],
	id: string,
	fallback: string | null = null
): Selection {
	const to = order.indexOf(id);
	if (to < 0) return sel;
	const own = sel.group === group && sel.anchor && order.includes(sel.anchor) ? sel.anchor : null;
	const anchor = own ?? (fallback && order.includes(fallback) ? fallback : null);
	if (!anchor) return only(group, id);
	const from = order.indexOf(anchor);
	const ids = order.slice(Math.min(from, to), Math.max(from, to) + 1);
	return { group, ids, anchor, cursor: id };
}

/**
 * `Shift+↑/↓` from the focused item `from`: the range end moves one step. Returns the
 * new selection and the item to focus (null when already at the edge).
 */
export function extendSelect(
	sel: Selection,
	group: string,
	order: string[],
	from: string,
	dir: 1 | -1
): { sel: Selection; focus: string | null } {
	const mine = sel.group === group;
	const cursor = mine && sel.cursor && order.includes(sel.cursor) ? sel.cursor : from;
	const next = order[order.indexOf(cursor) + dir];
	if (next === undefined || order.indexOf(cursor) < 0) return { sel, focus: null };
	const anchor = mine && sel.anchor && order.includes(sel.anchor) ? sel.anchor : from;
	return { sel: rangeSelect({ ...sel, group, anchor }, group, order, next), focus: next };
}

/** Drops ids that are gone (closed spaces). Same object when nothing changes. */
export function pruneSelection(sel: Selection, live: Set<string>): Selection {
	if (sel.ids.every((id) => live.has(id))) return sel;
	const ids = sel.ids.filter((id) => live.has(id));
	if (ids.length === 0) return NO_SELECTION;
	const keep = (x: string | null) => (x && live.has(x) ? x : ids[ids.length - 1]);
	return { ...sel, ids, anchor: keep(sel.anchor), cursor: keep(sel.cursor) };
}

export const isSelected = (sel: Selection, id: string): boolean => sel.ids.includes(id);

/** Selected ids of `group`, in `order`. */
export function selectedIn(sel: Selection, group: string, order: string[]): string[] {
	if (sel.group !== group) return [];
	const set = new Set(sel.ids);
	return order.filter((id) => set.has(id));
}

/** Group header text while items are selected. */
export const selectedLabel = (n: number): string => `${n} dipilih`;
