import { scoreLower } from './fuzzy';
import { spaceDescription } from './describe';
import { isLayoutNode, PRESETS } from './layouts';
import { spaceName } from './sidebar';
import type { SessionView } from './types';
import type { SavedLayout, Team } from './api';

export type PaletteItem = {
	id: string;
	kind: 'space' | 'agent' | 'session' | 'tab' | 'action';
	title: string;
	sub?: string;
	run: () => void | Promise<void>;
};

/** A palette action; features outside the palette build their entries with this. */
export function actionItem(id: string, title: string, run: () => void | Promise<void>): PaletteItem {
	return { id: `action:${id}`, kind: 'action', title, run };
}

/** What the palette does when an item runs; the app wires these to the real actions. */
export type PaletteHandlers = {
	focusSpace: (session: string, workspaceId: string) => void;
	jumpToAgent: (session: string, workspaceId: string, paneId: string) => void;
	openSession: (session: string) => void;
	focusTab: (session: string, tabId: string) => void;
	newSpace: () => void;
	newWorktree: () => void;
	newTeam: () => void;
	newTab: () => void;
	splitRight: () => void;
	splitDown: () => void;
	zoomPane: () => void;
	closePane: () => void;
	applyPreset: (id: string) => void;
	applySaved: (name: string) => void;
	stopSession: () => void;
	toggleMirror: () => void;
	toggleSidebar: () => void;
};

export type PaletteCtx = {
	/** Views of the open session tabs, in tab order. */
	views: SessionView[];
	active: string | null;
	layouts: SavedLayout[];
	handlers: PaletteHandlers;
	/** Items added by other features. */
	extra?: PaletteItem[];
};

const SEP = ' › ';

export function buildItems(ctx: PaletteCtx): PaletteItem[] {
	const h = ctx.handlers;
	const out: PaletteItem[] = [];
	for (const v of ctx.views) {
		for (const w of v.workspaces) {
			out.push({
				id: `space:${v.name}:${w.id}`,
				kind: 'space',
				title: `${v.name}${SEP}${spaceName(w)}`,
				run: () => h.focusSpace(v.name, w.id)
			});
		}
	}
	for (const v of ctx.views) {
		for (const p of v.panes) {
			if (!p.agent) continue;
			const ws = v.workspaces.find((w) => w.id === p.workspaceId);
			if (!ws) continue;
			out.push({
				id: `agent:${v.name}:${p.id}`,
				kind: 'agent',
				title: p.title || spaceDescription(ws, v),
				sub: `${v.name}${SEP}${spaceName(ws)}`,
				run: () => h.jumpToAgent(v.name, ws.id, p.id)
			});
		}
	}
	for (const v of ctx.views) {
		out.push({
			id: `session:${v.name}`,
			kind: 'session',
			title: v.name,
			sub: 'session',
			run: () => h.openSession(v.name)
		});
	}
	const view = ctx.views.find((v) => v.name === ctx.active);
	if (view?.focusedWorkspaceId) {
		const ws = view.workspaces.find((w) => w.id === view.focusedWorkspaceId);
		for (const t of view.tabs.filter((t) => t.workspaceId === view.focusedWorkspaceId)) {
			out.push({
				id: `tab:${view.name}:${t.id}`,
				kind: 'tab',
				title: t.label ?? `Tab ${t.number}`,
				sub: ws ? spaceName(ws) : undefined,
				run: () => h.focusTab(view.name, t.id)
			});
		}
	}
	const action = (id: string, title: string, run: () => void | Promise<void>): void => {
		out.push({ id: `action:${id}`, kind: 'action', title, run });
	};
	action('newSpace', 'Space baru', h.newSpace);
	action('newWorktree', 'Worktree baru…', h.newWorktree);
action('newTeam', 'Tim baru…', h.newTeam);
	action('newTab', 'Tab baru', h.newTab);
	action('splitRight', 'Split ke kanan', h.splitRight);
	action('splitDown', 'Split ke bawah', h.splitDown);
	action('zoom', 'Zoom pane', h.zoomPane);
	action('closePane', 'Tutup pane', h.closePane);
	for (const p of PRESETS) {
		action(`preset:${p.id}`, `Terapkan layout: ${p.label}`, () => h.applyPreset(p.id));
	}
	for (const l of ctx.layouts) {
		// A malformed saved layout cannot be applied, so it is not offered.
		if (!isLayoutNode(l.root)) continue;
		action(`saved:${l.name}`, `Terapkan layout: ${l.name}`, () => h.applySaved(l.name));
	}
	action('stopSession', 'Stop session…', h.stopSession);
	action('mirror', 'Tukar sisi layout', h.toggleMirror);
	action('sidebar', 'Tampil/sembunyikan sidebar', h.toggleSidebar);
	if (ctx.extra) out.push(...ctx.extra);
	return out;
}

const KIND_RANK: Record<PaletteItem['kind'], number> = {
	space: 0,
	agent: 0,
	session: 1,
	tab: 1,
	action: 2
};
const SUB_PENALTY = 4;

// Lowercased text per item, computed once, not per keystroke.
const lowered = new WeakMap<PaletteItem, { title: string; sub: string | null }>();

function score(item: PaletteItem, q: string): number | null {
	let l = lowered.get(item);
	if (!l) {
		l = { title: item.title.toLowerCase(), sub: item.sub ? item.sub.toLowerCase() : null };
		lowered.set(item, l);
	}
	const a = scoreLower(q, item.title, l.title);
	const b = l.sub !== null ? scoreLower(q, item.sub!, l.sub) : null;
	const bb = b === null ? null : b - SUB_PENALTY;
	if (a === null) return bb;
	return bb !== null && bb > a ? bb : a;
}

/** Empty query: spaces and agents first, then the rest. Otherwise by score, ties by kind. */
export function rankItems(items: PaletteItem[], query: string, limit = 50): PaletteItem[] {
	const q = query.toLowerCase().replace(/\s+/g, '');
	if (!q) {
		return items
			.map((item, i) => ({ item, i }))
			.sort((a, b) => KIND_RANK[a.item.kind] - KIND_RANK[b.item.kind] || a.i - b.i)
			.slice(0, limit)
			.map((x) => x.item);
	}
	const scored: { item: PaletteItem; s: number; i: number }[] = [];
	items.forEach((item, i) => {
		const s = score(item, q);
		if (s !== null) scored.push({ item, s, i });
	});
	scored.sort((a, b) => b.s - a.s || KIND_RANK[a.item.kind] - KIND_RANK[b.item.kind] || a.i - b.i);
	return scored.slice(0, limit).map((x) => x.item);
}

export type TeamAutoHandlers = {
	openApprovals: () => void;
	openMode: (session: string, name: string) => void;
	setManual: (session: string, name: string) => void;
	pause: (session: string, name: string) => void;
	resume: (session: string, name: string) => void;
};

/** Approval list, mode and pause actions for the live teams of `session`; `pending` counts open approvals. */
export function teamAutoItems(teams: Team[], session: string | null, pending: number, h: TeamAutoHandlers): PaletteItem[] {
	const live = session ? teams.filter((t) => t.session === session && !t.closed) : [];
	if (!session || (live.length === 0 && pending === 0)) return [];
	const out = [actionItem('approvals', `Approval tim (${pending})…`, h.openApprovals)];
	for (const t of live) {
		out.push(
			t.mode === 'fullAuto'
				? actionItem(`teamMode:${session}/${t.name}`, `Mode tim ${t.name}: Manual`, () => h.setManual(session, t.name))
				: actionItem(`teamMode:${session}/${t.name}`, `Mode tim ${t.name}: Full auto…`, () => h.openMode(session, t.name))
		);
		out.push(
			t.paused
				? actionItem(`teamResume:${session}/${t.name}`, `Lanjutkan tim ${t.name}`, () => h.resume(session, t.name))
				: actionItem(`teamPause:${session}/${t.name}`, `Jeda tim ${t.name}`, () => h.pause(session, t.name))
		);
	}
	return out;
}
