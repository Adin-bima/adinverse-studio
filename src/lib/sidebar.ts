import type { AgentRow } from './agents';
import type { SpaceGroup } from './grouping';
import type { AgentStatus, Pane, SessionView, Workspace } from './types';

export type MarkerKind = 'working' | 'blocked' | 'idle' | 'done' | 'none';
export type Marker = { kind: MarkerKind; text: string };

const MARKERS: Record<AgentStatus, Marker> = {
	working: { kind: 'working', text: 'Agent bekerja' },
	blocked: { kind: 'blocked', text: 'Menunggu kamu' },
	idle: { kind: 'idle', text: 'Agent diam' },
	done: { kind: 'done', text: 'Selesai' },
	unknown: { kind: 'none', text: 'Tidak ada agent' }
};

/** Status marker for an agent status (spec point 22). */
export function statusMarker(status: AgentStatus | null | undefined): Marker {
	return (status && MARKERS[status]) || MARKERS.unknown;
}

export type StatusFilter = 'all' | 'active' | 'blocked';

function matchesStatus(w: Workspace, f: StatusFilter): boolean {
	if (f === 'blocked') return w.agentStatus === 'blocked';
	if (f === 'active') return w.agentStatus === 'working' || w.agentStatus === 'blocked';
	return true;
}

/** "Semua · Aktif · Butuh kamu": Aktif = working or blocked, Butuh kamu = blocked. */
export function filterByStatus(groups: SpaceGroup[], f: StatusFilter): SpaceGroup[] {
	if (f === 'all') return groups;
	const out: SpaceGroup[] = [];
	for (const g of groups) {
		const main = g.main && matchesStatus(g.main, f) ? g.main : undefined;
		const worktrees = g.worktrees.filter((w) => matchesStatus(w, f));
		const others = g.others.filter((w) => matchesStatus(w, f));
		if (main || worktrees.length || others.length) out.push({ ...g, main, worktrees, others });
	}
	return out;
}

function basename(path: string): string {
	return path.replace(/\/+$/, '').split('/').pop() ?? '';
}

/**
 * Linked worktree: its label when the user renamed it, else the checkout folder name.
 * Otherwise the space label.
 */
export function spaceName(w: Workspace): string {
	if (!w.worktree?.isLinkedWorktree) return w.label;
	const auto = basename(w.worktree.checkoutPath);
	return w.label && w.label !== auto ? w.label : auto || w.label;
}

/** Checkout folder of a renamed linked worktree, shown under its name; else null. */
export function spaceFolder(w: Workspace): string | null {
	if (!w.worktree?.isLinkedWorktree) return null;
	const auto = basename(w.worktree.checkoutPath);
	return auto && auto !== spaceName(w) ? auto : null;
}

/** Working directory of the focused space: its focused pane, any pane, or the checkout. */
export function activeSpaceCwd(view: SessionView): string | null {
	const wsId = view.focusedWorkspaceId;
	if (!wsId) return null;
	const panes = view.panes.filter((p) => p.workspaceId === wsId);
	const focused =
		panes.find((p) => p.id === view.focusedPaneId) ?? panes.find((p) => p.focused) ?? null;
	const cwd = focused?.cwd ?? panes.find((p) => p.cwd)?.cwd ?? null;
	if (cwd) return cwd;
	return view.workspaces.find((w) => w.id === wsId)?.worktree?.checkoutPath ?? null;
}

const RANK: Record<AgentStatus, number> = { blocked: 4, working: 3, done: 2, idle: 1, unknown: 0 };

/** Most urgent agent status among the panes of a herdr tab. */
export function tabStatus(panes: Pane[], tabId: string): AgentStatus {
	let best: AgentStatus = 'unknown';
	for (const p of panes) {
		if (p.tabId !== tabId || !p.agent) continue;
		if (RANK[p.agentStatus] > RANK[best]) best = p.agentStatus;
	}
	return best;
}

/**
 * The blocked agent after `current` (session + pane), wrapping around.
 * Without a current match, the first one.
 */
export function nextBlockedAgent(
	rows: AgentRow[],
	current: { session: string; paneId: string } | null
): AgentRow | null {
	if (rows.length === 0) return null;
	const i = current
		? rows.findIndex((r) => r.session === current.session && r.paneId === current.paneId)
		: -1;
	return rows[(i + 1) % rows.length];
}

export const SIDEBAR_MIN = 200;
export const SIDEBAR_MAX = 600;
export const SIDEBAR_DEFAULT = 250;

/** Sidebar width within 200..600 px and, given the window width, at most half of it. */
export function clampWidth(w: number, windowWidth?: number): number {
	if (!Number.isFinite(w)) w = SIDEBAR_DEFAULT;
	let max = SIDEBAR_MAX;
	if (windowWidth && windowWidth > 0) max = Math.max(SIDEBAR_MIN, Math.min(max, Math.floor(windowWidth / 2)));
	return Math.round(Math.min(max, Math.max(SIDEBAR_MIN, w)));
}
