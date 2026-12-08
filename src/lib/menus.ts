import type { ArrowRight01Icon } from '@hugeicons/core-free-icons';
import type { TeamMode } from './api';
import type { Pane, SessionView, Tab, Workspace } from './types';
import type { SpaceGroup } from './grouping';
import { SPACE_COLORS } from './colors';
import { paneName } from './pane-actions';
import { spaceName } from './sidebar';
import { SORT_FIRST } from './space-move';
import { SORT_MODES, type SortMode } from './space-sort';

export type MenuItem =
	| {
			id: string;
			label: string;
			icon?: IconSvgObject;
			shortcut?: string;
			/** Tooltip. */
			title?: string;
			disabled?: boolean;
			danger?: boolean;
			children?: MenuItem[];
	  }
	| { id: 'sep' };

export type MenuModel = { header?: { title: string; sub?: string }; items: MenuItem[] };

/** The icon type is not exported by the package; every icon shares it. */
type IconSvgObject = typeof ArrowRight01Icon;

const SEP: MenuItem = { id: 'sep' };

/** The text carries the folder and socket paths of this machine. */
const AGENT_REF: MenuItem = {
	id: 'agentRef',
	label: 'Salin referensi untuk agent',
	title: 'Berisi path lokal (folder dan socket)',
	children: [
		{ id: 'agentRef:read', label: 'Baca saja' },
		{ id: 'agentRef:send', label: 'Bisa kirim' }
	]
};

/** `model` with the items whose id is in `ids` (at any depth) disabled. */
export function withDisabled(model: MenuModel, ids: string[]): MenuModel {
	const off = new Set(ids);
	const walk = (items: MenuItem[]): MenuItem[] =>
		items.map((i) => {
			if (!('label' in i)) return i;
			const next = off.has(i.id) ? { ...i, disabled: true } : { ...i };
			if (i.children) next.children = walk(i.children);
			return next;
		});
	return { ...model, items: walk(model.items) };
}

function colorChildren(colorIndex: number | null): MenuItem[] {
	return [
		...SPACE_COLORS.map((c, i) => ({
			id: `color:${i}`,
			label: c.name,
			disabled: colorIndex === i
		})),
		SEP,
		{ id: 'color:none', label: 'Tanpa warna', disabled: colorIndex === null }
	];
}

/** Tooltip of close/remove while a favorite's work is not done. */
export const FAV_LOCKED = 'Favorit belum selesai';

export function spaceMenu(
	ws: Workspace,
	ctx: {
		branch: string | null;
		favorite: boolean;
		colorIndex: number | null;
		queueable?: boolean;
		/** Favorite done state; `null`/absent = not a favorite. `false` locks close and remove. */
		done?: boolean | null;
	}
): MenuModel {
	const locked = ctx.done === false;
	const lock = locked ? { disabled: true, title: FAV_LOCKED } : {};
	const doneItem: MenuItem[] =
		ctx.done === false
			? [{ id: 'markDone', label: 'Tandai selesai' }]
			: ctx.done === true
				? [{ id: 'markActive', label: 'Tandai belum selesai' }]
				: [];
	const items: MenuItem[] = [
		{ id: 'rename', label: 'Rename…', shortcut: 'F2' },
		{ id: 'color', label: 'Warna', children: colorChildren(ctx.colorIndex) },
		{ id: 'newTab', label: 'Tab baru di space ini' },
		// A task runs in the space's folder; without one there is nothing to queue.
		{ id: 'queue', label: 'Tambahkan ke antrian…', disabled: !ctx.queueable },
		SEP,
		{ id: 'copyPath', label: 'Salin path' },
		{ id: 'copySpaceId', label: 'Salin ID space' },
		AGENT_REF,
		{ id: 'openFolder', label: 'Buka folder' },
		ctx.favorite
			? { id: 'unfavorite', label: 'Hapus dari favorit' }
			: { id: 'favorite', label: 'Favoritkan' },
		...doneItem,
		SEP,
		{ id: 'close', label: 'Tutup space', danger: true, ...lock }
	];
	if (ws.worktree?.isLinkedWorktree) {
		items.push({ id: 'removeWorktree', label: 'Hapus worktree…', danger: true, ...lock });
	}
	return { header: { title: spaceName(ws), sub: ctx.branch ?? undefined }, items };
}

export type BulkMoveTargets = {
	/** The group shows herdr's order; otherwise reorder items are disabled. */
	herdrOrder: boolean;
	top: boolean;
	bottom: boolean;
	/** Spaces of the group the selection can go before (main checkout and selected ones excluded). */
	before: { id: string; label: string }[];
};

const ALL_LINKED_ONLY = 'Hanya bila semua yang dipilih worktree';

/** Right-click menu for several selected spaces (spec point 29). */
export function bulkSpaceMenu(
	spaces: Workspace[],
	ctx: {
		allFavorite: boolean;
		colorIndex: number | null;
		move: BulkMoveTargets;
		/** Names of selected favorites whose work is not done; any locks close and remove. */
		locked?: string[];
	}
): MenuModel {
	const n = spaces.length;
	const locked = ctx.locked ?? [];
	const lockTitle = locked.length ? `${FAV_LOCKED}: ${locked.join(', ')}` : null;
	const allLinked = n > 0 && spaces.every((w) => w.worktree?.isLinkedWorktree);
	const m = ctx.move;
	const moveItem = (id: string, label: string, ok: boolean, children?: MenuItem[]): MenuItem => ({
		id,
		label,
		disabled: !m.herdrOrder || !ok,
		...(m.herdrOrder ? {} : { title: SORT_FIRST }),
		...(children ? { children } : {})
	});
	const before = m.before.map((b) => ({ id: `moveBefore:${b.id}`, label: b.label }));
	const items: MenuItem[] = [
		ctx.allFavorite
			? { id: 'unfavorite', label: 'Hapus dari favorit' }
			: { id: 'favorite', label: 'Favoritkan' },
		{ id: 'color', label: 'Warna', children: colorChildren(ctx.colorIndex) },
		SEP,
		{ id: 'copyIds', label: 'Salin ID' },
		AGENT_REF,
		SEP,
		moveItem('moveTop', 'Pindah ke atas grup', m.top),
		moveItem('moveBottom', 'Pindah ke bawah grup', m.bottom),
		moveItem('moveBefore', 'Pindah sebelum', before.length > 0, m.herdrOrder && before.length ? before : undefined),
		SEP,
		{ id: 'close', label: `Tutup ${n} space`, danger: true, ...(lockTitle ? { disabled: true, title: lockTitle } : {}) },
		{
			id: 'removeWorktrees',
			label: `Hapus ${n} worktree…`,
			danger: true,
			disabled: !allLinked || !!lockTitle,
			...(lockTitle ? { title: lockTitle } : allLinked ? {} : { title: ALL_LINKED_ONLY })
		}
	];
	return { header: { title: `${n} space dipilih` }, items };
}

/** "Urutkan" menu of a group; the current mode is shown disabled (like the colour picker). */
export function sortMenu(current: SortMode): MenuModel {
	return {
		header: { title: 'Urutkan', sub: 'Hanya tampilan; urutan herdr tidak berubah' },
		items: SORT_MODES.map((m) => ({ id: `sort:${m.id}`, label: m.label, disabled: m.id === current }))
	};
}

export function groupMenu(
	g: SpaceGroup,
	ctx: { collapsed: boolean; colorIndex: number | null }
): MenuModel {
	const items: MenuItem[] = [
		{ id: 'toggle', label: ctx.collapsed ? 'Buka grup' : 'Tutup grup' }
	];
	if (g.key !== '') {
		items.push(
			{ id: 'color', label: 'Warna', children: colorChildren(ctx.colorIndex) },
			{ id: 'newWorktree', label: 'Worktree baru…' },
			{ id: 'newTeam', label: 'Tim baru…' }
		);
	}
	return { header: { title: g.name }, items };
}

export function sessionTabMenu(
	name: string,
	ctx: { running: boolean; favorite: boolean }
): MenuModel {
	const items: MenuItem[] = [
		ctx.favorite
			? { id: 'unfavorite', label: 'Hapus dari favorit' }
			: { id: 'favorite', label: 'Favoritkan' },
		{ id: 'closeTab', label: 'Tutup tab' }
	];
	if (ctx.running) items.push(SEP, { id: 'stop', label: 'Stop session…', danger: true });
	return { header: { title: name }, items };
}

export function herdrTabMenu(tab: Tab): MenuModel {
	return {
		header: { title: tab.label ?? `Tab ${tab.number}` },
		items: [
			{ id: 'rename', label: 'Rename…' },
			{ id: 'newTab', label: 'Tab baru' },
			{ id: 'saveLayout', label: 'Simpan layout ini…' },
			{ id: 'copyTabId', label: 'Salin ID tab' },
			AGENT_REF,
			SEP,
			{ id: 'close', label: 'Tutup tab', danger: true }
		]
	};
}

/** Alt+K as a menu item; the popover and its draft are the same as for the key. */
export const MENTION_LABEL = 'Mention ke agent (Alt+K)';
const MENTION: MenuItem = { id: 'mention', label: MENTION_LABEL };

/** Right-click inside a viewer (code, rendered markdown or table): the selection or block under the pointer. */
export function viewerContentMenu(rel: string, ctx: { canCopy: boolean; canSelectAll?: boolean }): MenuModel {
	return {
		header: { title: basename(rel) },
		items: [
			{ id: 'copy', label: 'Salin', disabled: !ctx.canCopy },
			...(ctx.canSelectAll ? [{ id: 'selectAll', label: 'Pilih semua' }] : []),
			SEP,
			MENTION
		]
	};
}

/** Right-click on a file or folder row of the explorer tree. */
export function treeEntryMenu(rel: string): MenuModel {
	return { header: { title: basename(rel) || rel }, items: [MENTION] };
}

export type LayoutMenuEntries = {
	presets: { id: string; label: string; disabled?: boolean }[];
	saved: { name: string; label?: string; disabled?: boolean }[];
};

export function paneMenu(
	pane: Pane,
	ctx: {
		tabs: Tab[];
		workspaces: Workspace[];
		layouts: LayoutMenuEntries;
	}
): MenuModel {
	const siblings = ctx.tabs.filter(
		(t) => t.workspaceId === pane.workspaceId && t.id !== pane.tabId
	);
	const move: MenuItem[] = [
		...siblings.map((t) => ({ id: `move:tab:${t.id}`, label: t.label ?? `Tab ${t.number}` })),
		...(siblings.length ? [SEP] : []),
		{ id: 'move:newTab', label: 'Tab baru' },
		{ id: 'move:newSpace', label: 'Space baru' }
	];
	const layout: MenuItem[] = [
		...ctx.layouts.presets.map((p) => ({
			id: `layout:preset:${p.id}`,
			label: p.label,
			disabled: p.disabled
		})),
		...(ctx.layouts.saved.length
			? [
					SEP,
					...ctx.layouts.saved.map((l) => ({
						id: `layout:saved:${l.name}`,
						label: l.label ?? l.name,
						disabled: l.disabled
					})),
					{
						id: 'layout:delete',
						label: 'Hapus',
						children: ctx.layouts.saved.map((l) => ({
							id: `layout:delete:${l.name}`,
							label: l.name
						}))
					}
				]
			: []),
		SEP,
		{ id: 'saveLayout', label: 'Simpan layout ini…' }
	];
	return {
		header: { title: paneName(pane) },
		items: [
			{ id: 'splitRight', label: 'Split ke kanan' },
			{ id: 'splitDown', label: 'Split ke bawah' },
			{ id: 'zoom', label: 'Zoom' },
			{ id: 'rename', label: 'Rename pane…' },
			{ id: 'move', label: 'Pindah ke', children: move },
			{ id: 'layout', label: 'Layout', children: layout },
			SEP,
			{ id: 'copyScreen', label: 'Salin isi layar' },
			{ id: 'copyPaneId', label: 'Salin ID pane' },
			{ id: 'copySpaceId', label: 'Salin ID space' },
			AGENT_REF,
			{ id: 'paste', label: 'Tempel' },
			SEP,
			{ id: 'close', label: 'Tutup pane', danger: true }
		]
	};
}

function workingCount(panes: Pane[]): { working: number } | null {
	const working = panes.filter((p) => p.agentStatus === 'working').length;
	return working > 0 ? { working } : null;
}

/** Closing a space asks first only while one of its agents is working. */
export function closeSpaceNeedsConfirm(
	view: SessionView,
	workspaceId: string
): { working: number } | null {
	return workingCount(view.panes.filter((p) => p.workspaceId === workspaceId));
}

/** Closing a herdr tab asks first only while one of its agents is working. */
export function closeTabNeedsConfirm(view: SessionView, tabId: string): { working: number } | null {
	return workingCount(view.panes.filter((p) => p.tabId === tabId));
}

function basename(path: string): string {
	return path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '';
}

/** Space path: the checkout, else the cwd of its focused pane or any pane with one. */
export function spacePath(view: SessionView, ws: Workspace): string | null {
	if (ws.worktree) return ws.worktree.checkoutPath;
	const panes = view.panes.filter((p) => p.workspaceId === ws.id);
	const focused = panes.find((p) => p.id === view.focusedPaneId) ?? panes.find((p) => p.focused);
	return focused?.cwd ?? panes.find((p) => p.cwd)?.cwd ?? null;
}

/** herdr's automatic space name, sent when a rename is cleared; "" when unknown. */
export function spaceAutoName(view: SessionView, ws: Workspace): string {
	const path = spacePath(view, ws);
	return path ? basename(path) : '';
}

export function teamMenu(ctx: { collapsed: boolean; name: string; mode: TeamMode; paused: boolean }): MenuModel {
	return {
		header: { title: ctx.name },
		items: [
			{ id: 'toggle', label: ctx.collapsed ? 'Buka grup' : 'Tutup grup' },
			SEP,
			{ id: 'mode', label: ctx.mode === 'manual' ? 'Mode: Full auto…' : 'Mode: Manual' },
			{ id: 'pause', label: ctx.paused ? 'Lanjutkan tim' : 'Jeda tim' },
			SEP,
			{ id: 'closeTeam', label: 'Tutup tim…', danger: true }
		]
	};
}
