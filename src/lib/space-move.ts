/**
 * Reordering spaces = herdr's own order (spec points 12 and 29), so the TUI follows.
 * Indexes and "before" ids come from the server's global order, never the visual list.
 */

export type MoveWhere =
	| { kind: 'top' }
	| { kind: 'bottom' }
	| { kind: 'up' }
	| { kind: 'down' }
	| { kind: 'before'; id: string };

export type MovePlan =
	| { method: 'workspace.move'; params: { workspace_id: string; insert_index: number } }
	| {
			method: 'workspace.move_block';
			params: { workspace_ids: string[]; before_workspace_id: string | null };
	  };

/** First id of `global` after `id` that is not moving; null = end of the list. */
function nextStaying(global: string[], id: string, moving: Set<string>): string | null {
	for (let i = global.indexOf(id) + 1; i < global.length; i++) {
		if (!moving.has(global[i])) return global[i];
	}
	return null;
}

/**
 * The herdr call that moves `selected` within its group.
 * `global`: every workspace id in server order. `members`: the group's movable ids in
 * server order (the main checkout excluded: it stays pinned first in the GUI).
 * Null when the group's order would not change or the target is not valid.
 */
export function planMove(
	global: string[],
	members: string[],
	selected: string[],
	where: MoveWhere
): MovePlan | null {
	const memberSet = new Set(members);
	const moving = new Set(selected.filter((id) => memberSet.has(id)));
	if (moving.size === 0) return null;
	// Server order, as herdr wants the block.
	const block = global.filter((id) => moving.has(id));
	const staying = members.filter((id) => !moving.has(id));
	if (staying.length === 0) return null;
	const firstSel = members.findIndex((id) => moving.has(id));
	const lastSel = members.length - 1 - [...members].reverse().findIndex((id) => moving.has(id));

	let before: string | null;
	switch (where.kind) {
		case 'top':
			before = staying[0];
			break;
		case 'bottom':
			before = nextStaying(global, staying[staying.length - 1], moving);
			break;
		case 'up': {
			const prev = members.slice(0, firstSel).filter((id) => !moving.has(id)).pop();
			if (!prev) return null;
			before = prev;
			break;
		}
		case 'down': {
			const next = members.slice(lastSel + 1).find((id) => !moving.has(id));
			if (!next) return null;
			before = nextStaying(global, next, moving);
			break;
		}
		case 'before':
			if (!staying.includes(where.id)) return null;
			before = where.id;
			break;
	}

	const rest = global.filter((id) => !moving.has(id));
	const at = before === null ? rest.length : rest.indexOf(before);
	const result = [...rest.slice(0, at), ...block, ...rest.slice(at)];
	// Only the order inside the group counts; other groups' spaces around it may shift.
	const after = result.filter((id) => memberSet.has(id));
	if (after.every((id, i) => id === members[i])) return null;
	if (block.length === 1) {
		// herdr's `insert_index` is a slot in the list as it is now, moved space included:
		// the space goes in front of whatever sits there (ABCD, A→2 = BACD; length = end).
		const index = before === null ? global.length : global.indexOf(before);
		return { method: 'workspace.move', params: { workspace_id: block[0], insert_index: index } };
	}
	return { method: 'workspace.move_block', params: { workspace_ids: block, before_workspace_id: before } };
}

/** Hint on reorder items while the group shows another order. */
export const SORT_FIRST = "Ubah urutan ke 'Urutan herdr' dulu";
