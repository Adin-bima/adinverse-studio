/**
 * "Urutkan" for a sidebar group (spec point 29): a GUI view only, herdr's order never
 * changes. Stable: ties keep herdr order. The main checkout of a repo group stays first.
 */
import type { SpaceGroup } from './grouping';
import { spaceName } from './sidebar';
import type { SessionView, Workspace } from './types';

export type SortMode = 'herdr' | 'name' | 'activity' | 'status';

export const SORT_MODES: readonly { id: SortMode; label: string }[] = [
	{ id: 'herdr', label: 'Urutan herdr' },
	{ id: 'name', label: 'Nama A–Z' },
	{ id: 'activity', label: 'Aktivitas terakhir' },
	{ id: 'status', label: 'Status' }
];

const MODE_IDS = new Set<string>(SORT_MODES.map((m) => m.id));

export function parseSortMode(v: unknown): SortMode {
	return typeof v === 'string' && MODE_IDS.has(v) ? (v as SortMode) : 'herdr';
}

/** Per session, group key ("" = "Space lain") to a mode other than "herdr". */
export type GroupSort = Record<string, Record<string, SortMode>>;

/** Lenient: bad sessions, entries and modes are dropped. */
export function parseGroupSort(v: unknown): GroupSort {
	const out: GroupSort = {};
	if (!v || typeof v !== 'object' || Array.isArray(v)) return out;
	for (const [session, groups] of Object.entries(v)) {
		if (!groups || typeof groups !== 'object' || Array.isArray(groups)) continue;
		const m: Record<string, SortMode> = {};
		for (const [key, mode] of Object.entries(groups)) {
			const p = parseSortMode(mode);
			if (p !== 'herdr') m[key] = p;
		}
		if (Object.keys(m).length) out[session] = m;
	}
	return out;
}

export function groupSortOf(
	map: Record<string, Record<string, string>> | undefined,
	session: string,
	key: string
): SortMode {
	return parseSortMode(map?.[session]?.[key]);
}

/** `map` with the group's mode set; "herdr" removes the entry. */
export function withGroupSort(map: GroupSort, session: string, key: string, mode: SortMode): GroupSort {
	const groups = { ...(map[session] ?? {}) };
	if (mode === 'herdr') delete groups[key];
	else groups[key] = mode;
	const out = { ...map };
	if (Object.keys(groups).length) out[session] = groups;
	else delete out[session];
	return out;
}

export type SortContext = {
	/** Workspace id to the last time (ms) its status changed or it got focus. */
	activity: Record<string, number>;
	/** Spaces with an unseen agent. */
	unseen: Set<string>;
};

/** "Status": butuh kamu, sedang jalan, selesai belum dilihat, then the rest. */
function statusRank(w: Workspace, unseen: Set<string>): number {
	if (w.agentStatus === 'blocked') return 0;
	if (w.agentStatus === 'working') return 1;
	if (unseen.has(w.id)) return 2;
	return 3;
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** `list` sorted by `mode`; `Array.prototype.sort` is stable, so ties keep herdr order. */
export function sortSpaces(list: Workspace[], mode: SortMode, ctx: SortContext): Workspace[] {
	if (mode === 'herdr' || list.length < 2) return list;
	const out = [...list];
	if (mode === 'name') out.sort((a, b) => collator.compare(spaceName(a), spaceName(b)));
	else if (mode === 'activity')
		out.sort((a, b) => (ctx.activity[b.id] ?? 0) - (ctx.activity[a.id] ?? 0));
	else out.sort((a, b) => statusRank(a, ctx.unseen) - statusRank(b, ctx.unseen));
	return out;
}

/** The group with its items sorted; the main checkout stays where it is (first). */
export function sortGroup(g: SpaceGroup, mode: SortMode, ctx: SortContext): SpaceGroup {
	if (mode === 'herdr') return g;
	return { ...g, worktrees: sortSpaces(g.worktrees, mode, ctx), others: sortSpaces(g.others, mode, ctx) };
}

/**
 * Records `now` for each space whose agent status changed or that just got focus.
 * Ids of spaces that no longer exist are dropped. Same object when nothing changed. A first view records only the focused space.
 */
export function noteActivity(
	prev: Record<string, number>,
	before: SessionView | undefined,
	after: SessionView,
	now: number
): Record<string, number> {
	let out = prev;
	const set = (id: string) => {
		if (out === prev) out = { ...prev };
		out[id] = now;
	};
	// Closed spaces drop out, so the map does not grow over a long session.
	const live = new Set(after.workspaces.map((w) => w.id));
	for (const id of Object.keys(prev)) {
		if (live.has(id)) continue;
		if (out === prev) out = { ...prev };
		delete out[id];
	}
	const old = new Map((before?.workspaces ?? []).map((w) => [w.id, w]));
	for (const w of after.workspaces) {
		const o = old.get(w.id);
		if (o && o.agentStatus !== w.agentStatus) set(w.id);
	}
	const f = after.focusedWorkspaceId;
	if (f && f !== before?.focusedWorkspaceId) set(f);
	return out;
}
