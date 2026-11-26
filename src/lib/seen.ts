import type { Pane, SessionView } from './types';

/** Session, then pane id, to the `stateChangeSeq` already seen. */
export type SeenMap = Record<string, Record<string, number>>;

export type AgentRef = { session: string; workspaceId: string; paneId: string; unseen?: boolean };

const WATCHED = new Set(['done', 'blocked', 'idle']);

/**
 * Agent panes without an entry get their current counter on a session's
 * first snapshot (`fresh`), so agents that already finished before the app
 * looked do not show as unseen. Panes that appear later and are already
 * done or blocked start at 0, so they count as unseen. Other late panes take
 * their current counter and are passed to `late`: that counter can still be
 * stale (herdr sends it only in snapshots), see `settleLate`.
 */
export function baseline(
	views: SessionView[],
	seen: SeenMap,
	fresh: (session: string) => boolean = () => true,
	late: (session: string, paneId: string) => void = () => {}
): SeenMap {
	let out = seen;
	for (const v of views) {
		const initial = fresh(v.name);
		for (const p of v.panes) {
			if (!p.agent || out[v.name]?.[p.id] !== undefined) continue;
			if (out === seen) out = { ...seen };
			const finished = p.agentStatus === 'done' || p.agentStatus === 'blocked';
			let seq = p.stateChangeSeq;
			if (!initial && finished) seq = 0;
			else if (!initial) late(v.name, p.id);
			out[v.name] = { ...out[v.name], [p.id]: seq };
		}
	}
	return out;
}

/** Key of a pane in the `pending` set of `settleLate`. */
export const paneKey = (session: string, paneId: string) => `${session}\u0000${paneId}`;

/**
 * Late panes keep watching for their first counter change: when it arrives
 * while the agent is not done or blocked, it was the snapshot catching up,
 * so it becomes the baseline instead of an unseen marker. Settled or gone
 * panes leave `pending`.
 */
export function settleLate(views: SessionView[], seen: SeenMap, pending: Set<string>): SeenMap {
	if (pending.size === 0) return seen;
	let out = seen;
	for (const v of views) {
		for (const p of v.panes) {
			const key = paneKey(v.name, p.id);
			if (!pending.has(key)) continue;
			const base = out[v.name]?.[p.id];
			if (base === undefined || p.stateChangeSeq === base) continue;
			pending.delete(key);
			if (p.agentStatus === 'done' || p.agentStatus === 'blocked') continue;
			if (out === seen) out = { ...seen };
			out[v.name] = { ...out[v.name], [p.id]: p.stateChangeSeq };
		}
		if (v.panes.length === 0) continue;
		const live = new Set(v.panes.map((p) => paneKey(v.name, p.id)));
		const prefix = paneKey(v.name, '');
		for (const key of pending) if (key.startsWith(prefix) && !live.has(key)) pending.delete(key);
	}
	return out;
}

/**
 * Drops entries of panes that are gone, for sessions whose view is loaded.
 * A view with no panes is skipped: a transient empty refresh must not wipe the state.
 */
export function prune(views: SessionView[], seen: SeenMap): SeenMap {
	let out = seen;
	for (const v of views) {
		const entries = out[v.name];
		if (!entries || v.panes.length === 0) continue;
		const live = new Set(v.panes.map((p) => p.id));
		const keep = Object.entries(entries).filter(([id]) => live.has(id));
		if (keep.length === Object.keys(entries).length) continue;
		if (out === seen) out = { ...seen };
		out[v.name] = Object.fromEntries(keep);
	}
	return out;
}

/** Idle only counts because the counter rises on the move from working. */
export function isUnseen(pane: Pane, seenSeq: number | undefined): boolean {
	if (pane.agent == null || !WATCHED.has(pane.agentStatus)) return false;
	// A counter below the saved one means herdr restarted or reused the pane id.
	if (seenSeq !== undefined && pane.stateChangeSeq < seenSeq) {
		return pane.agentStatus === 'done' || pane.agentStatus === 'blocked';
	}
	return pane.stateChangeSeq > (seenSeq ?? Infinity);
}

export function hasUnseen(session: string, panes: Pane[], seen: SeenMap): boolean {
	return panes.some((p) => isUnseen(p, seen[session]?.[p.id]));
}

/** Ids of the workspaces of `session` that hold an unseen agent pane. */
export function unseenWorkspaces(session: string, panes: Pane[], seen: SeenMap): Set<string> {
	const out = new Set<string>();
	for (const p of panes) {
		if (!out.has(p.workspaceId) && isUnseen(p, seen[session]?.[p.id])) out.add(p.workspaceId);
	}
	return out;
}

export function markSeen(seen: SeenMap, session: string, pane: Pane): SeenMap {
	return { ...seen, [session]: { ...seen[session], [pane.id]: pane.stateChangeSeq } };
}

/** Panes the user can see now: focused tab of the active session in a focused window. */
export function visiblePanes(view: SessionView, active: boolean, windowFocused: boolean): string[] {
	if (!active || !windowFocused || !view.focusedTabId) return [];
	if (view.layout?.zoomed && view.layout.tabId === view.focusedTabId) {
		return view.focusedPaneId ? [view.focusedPaneId] : [];
	}
	return view.panes.filter((p) => p.tabId === view.focusedTabId).map((p) => p.id);
}

/** Unseen first, then blocked, then the rest; session tab order, then server order. */
export function agentOrder(views: SessionView[], seen: SeenMap): AgentRef[] {
	const groups: AgentRef[][] = [[], [], []];
	for (const v of views) {
		for (const p of v.panes) {
			if (!p.agent) continue;
			const unseen = isUnseen(p, seen[v.name]?.[p.id]);
			const ref = { session: v.name, workspaceId: p.workspaceId, paneId: p.id, unseen };
			if (unseen) groups[0].push(ref);
			else if (p.agentStatus === 'blocked') groups[1].push(ref);
			else groups[2].push(ref);
		}
	}
	return groups.flat();
}

/** Next or previous agent, wrapping; without a match, the first or last. */
export function stepAgent(
	order: AgentRef[],
	current: { session: string; paneId: string } | null,
	delta: 1 | -1
): AgentRef | null {
	if (order.length === 0) return null;
	const i = current
		? order.findIndex((r) => r.session === current.session && r.paneId === current.paneId)
		: -1;
	if (i < 0) return delta === 1 ? order[0] : order[order.length - 1];
	return order[(i + delta + order.length) % order.length];
}

/** Tooltip text: the status, plus a note while it has not been looked at. */
export const unseenText = (text: string, unseen: boolean): string =>
	unseen ? `${text} \u00b7 belum dilihat` : text;

/**
 * Ctrl+Shift+] / [: any unseen agent other than the current one comes first
 * (first for next, last for previous); otherwise a plain wrapping step.
 */
export function navigateAgent(
	order: AgentRef[],
	current: { session: string; paneId: string } | null,
	delta: 1 | -1
): AgentRef | null {
	const others = order.filter(
		(r) => r.unseen && !(current && r.session === current.session && r.paneId === current.paneId)
	);
	if (others.length) return delta === 1 ? others[0] : others[others.length - 1];
	return stepAgent(order, current, delta);
}

/** A remembered jump target is stale once focus moved elsewhere on its own. */
export function jumpStale(
	jump: { session: string; paneId: string; at?: number },
	focus: { session: string; paneId: string } | null,
	now: number,
	graceMs = 1500
): boolean {
	if (focus && focus.session === jump.session && focus.paneId === jump.paneId) return false;
	return now - (jump.at ?? 0) > graceMs;
}
