/**
 * Drag & drop reordering of sidebar spaces (Jira style). Pure: the sidebar measures the
 * items and sends one herdr call per drop. The order math is `planMove`'s, so a drag
 * lands exactly where the menu "Pindah sebelum…" would put it.
 */
import { planMove, SORT_FIRST, type MovePlan, type MoveWhere } from './space-move';
import { selectedIn, type Selection } from './space-select';
import type { SortMode } from './space-sort';

/** Pointer travel (px) before a press becomes a drag; a shorter press stays a click. */
export const DRAG_THRESHOLD = 4;

export function pastThreshold(dx: number, dy: number, threshold = DRAG_THRESHOLD): boolean {
	return dx * dx + dy * dy > threshold * threshold;
}

/**
 * Ids a drag from `id` moves: the whole selection (in `order`, the group as shown) when
 * `id` is part of it, else `id` alone. The selection itself never changes.
 */
export function dragIds(sel: Selection, group: string, id: string, order: string[]): string[] {
	const picked = selectedIn(sel, group, order);
	return picked.includes(id) ? picked : [id];
}

export const MAIN_PINNED = 'Checkout utama selalu di atas';
export const MIXED_GROUPS = 'Space dari grup berbeda tidak bisa diseret bersama';

/**
 * Why a drag of `ids` (pressed on `pressed`) cannot start; null = it can.
 * `groupOf` maps an id to its group key, `mainIds` are the pinned main checkouts.
 */
export function dragBlockedReason(opts: {
	pressed: string;
	ids: string[];
	groupOf: (id: string) => string | undefined;
	mainIds: Set<string>;
	sort: SortMode;
}): string | null {
	const { pressed, ids, groupOf, mainIds, sort } = opts;
	const groups = new Set(ids.map(groupOf));
	if (groups.size !== 1 || groups.has(undefined)) return MIXED_GROUPS;
	if (sort !== 'herdr') return SORT_FIRST;
	if (mainIds.has(pressed)) return MAIN_PINNED;
	return null;
}

export type Span = { top: number; bottom: number };

/**
 * Insertion slot for pointer `y` over the group's movable items (`rects`, list order):
 * the number of items whose middle is above `y`, 0..rects.length.
 */
export function slotAt(y: number, rects: Span[]): number {
	let slot = 0;
	for (const r of rects) {
		if (y > (r.top + r.bottom) / 2) slot++;
		else break;
	}
	return slot;
}

/**
 * Where a drop at `slot` of `visible` (the group's movable items as shown, main checkout
 * excluded) sends the block, as a `planMove` target. Members hidden by a search or filter
 * keep their place: a drop below the last shown item lands right after it.
 */
export function dropWhere(
	visible: string[],
	members: string[],
	moving: Set<string>,
	slot: number
): MoveWhere | null {
	const after = visible.slice(slot).find((id) => !moving.has(id));
	if (after) return { kind: 'before', id: after };
	const last = visible
		.slice(0, slot)
		.filter((id) => !moving.has(id))
		.pop();
	if (!last) return null;
	const next = members.slice(members.indexOf(last) + 1).find((id) => !moving.has(id));
	return next ? { kind: 'before', id: next } : { kind: 'bottom' };
}

/**
 * The one herdr call for a drop, or null when nothing would change (dropped where the
 * block already is) or the target is not valid. `global` is every workspace id in server
 * order, `members` the group's movable ids in server order.
 */
export function planDrop(
	global: string[],
	members: string[],
	visible: string[],
	ids: string[],
	slot: number
): MovePlan | null {
	const memberSet = new Set(members);
	const moving = new Set(ids.filter((id) => memberSet.has(id)));
	if (moving.size === 0) return null;
	const shown = visible.filter((id) => memberSet.has(id));
	if (slot < 0 || slot > shown.length) return null;
	// Hidden members can make a drop a no-op that planMove cannot see: compare what is shown.
	const rest = shown.filter((id) => !moving.has(id));
	const at = shown.slice(0, slot).filter((id) => !moving.has(id)).length;
	const after = [...rest.slice(0, at), ...shown.filter((id) => moving.has(id)), ...rest.slice(at)];
	if (after.every((id, i) => id === shown[i])) return null;
	const where = dropWhere(shown, members, moving, slot);
	return where ? planMove(global, members, [...moving], where) : null;
}

/**
 * 1-based place of the block's first item in the group as shown once dropped
 * (`pinned` = items above the movable ones, i.e. the main checkout).
 */
export function dropPosition(visible: string[], ids: string[], slot: number, pinned = 0): number {
	const moving = new Set(ids);
	return pinned + visible.slice(0, slot).filter((id) => !moving.has(id)).length + 1;
}

/** Ghost text next to the pointer. */
export function ghostLabel(names: string[]): string {
	return names.length === 1 ? names[0] : `${names.length} space`;
}

/** Screen reader text after a drop. */
export const movedText = (n: number): string => `Dipindah ke posisi ${n}`;

/** Auto-scroll step (px per frame) for pointer `y` near the edges of `box`; 0 = none. */
export function autoScrollStep(y: number, box: Span, edge = 32, max = 14): number {
	if (box.bottom - box.top <= edge * 2) return 0;
	if (y < box.top + edge) return -Math.ceil(max * Math.min(1, (box.top + edge - y) / edge));
	if (y > box.bottom - edge) return Math.ceil(max * Math.min(1, (y - (box.bottom - edge)) / edge));
	return 0;
}
