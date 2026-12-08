import type { FavSession, FavSpace, SessionInfo } from './api';
import { placeMatches, placeOf } from './places';
import { spaceName } from './sidebar';
import type { AgentStatus, SessionView, Workspace } from './types';

export type FavRow = {
	session: string;
	workspaceId: string;
	label: string;
	status: AgentStatus | null;
	open: boolean;
	done: boolean;
};

/** The live space of `f`, or null when it is not there or the id now names another folder. */
function liveSpace(f: FavSpace, v: SessionView | undefined): Workspace | null {
	const ws = v?.workspaces.find((w) => w.id === f.workspaceId);
	if (!v || !ws) return null;
	return !f.path || placeMatches(f.path, v, ws) ? ws : null;
}

/**
 * A favorite is gone only when its session is loaded and no longer has the
 * space, or the space is a checkout other than the saved one. A plain space
 * whose panes are in another folder (a `cd`, or herdr reusing the id after a
 * restart) is only hidden: its entry stays, and shows again once a pane is
 * back in the saved folder.
 */
function gone(f: FavSpace, views: Record<string, SessionView>): boolean {
	const v = views[f.session];
	// An empty list is taken as a transient refresh, not as every space closed.
	if (!v || v.workspaces.length === 0) return false;
	const ws = v.workspaces.find((w) => w.id === f.workspaceId);
	if (!ws) return true;
	return !!ws.worktree && !!f.path && ws.worktree.checkoutPath !== f.path;
}

/** Ids of the spaces of `session` that a favorite currently matches. */
export function favoriteIds(favs: FavSpace[], session: string, view: SessionView | undefined): Set<string> {
	const out = new Set<string>();
	for (const f of favs) {
		if (f.session !== session) continue;
		if (!view || liveSpace(f, view)) out.add(f.workspaceId);
	}
	return out;
}

export function favoriteRows(
	favs: FavSpace[],
	views: Record<string, SessionView>,
	openTabs: string[]
): FavRow[] {
	const open = new Set(openTabs);
	const rows: FavRow[] = [];
	const listed = new Set<string>();
	for (const f of favs) {
		const isOpen = open.has(f.session);
		const v = isOpen ? views[f.session] : undefined;
		if (isOpen && gone(f, views)) continue;
		const ws = liveSpace(f, v);
		// A loaded space in another folder: hidden, not dropped.
		if (v && v.workspaces.some((w) => w.id === f.workspaceId) && !ws) continue;
		const key = `${f.session}/${f.workspaceId}`;
		if (listed.has(key)) continue;
		listed.add(key);
		rows.push({
			session: f.session,
			workspaceId: f.workspaceId,
			label: ws ? spaceName(ws) : f.label,
			status: ws?.agentStatus ?? null,
			open: isOpen,
			done: !!f.done
		});
	}
	return rows;
}

/** Same array when nothing is dropped, so a prefs update can be skipped. */
export function pruneFavorites(favs: FavSpace[], views: Record<string, SessionView>): FavSpace[] {
	const keep = favs.filter((f) => !gone(f, views));
	return keep.length === favs.length ? favs : keep;
}

/**
 * Stored labels follow renames, and an entry saved without a folder gets one
 * on its first match. A space whose folder no longer matches is left alone
 * (`pruneFavorites` drops it). Same array when nothing differs.
 */
export function refreshLabels(favs: FavSpace[], views: Record<string, SessionView>): FavSpace[] {
	let out = favs;
	favs.forEach((f, i) => {
		const v = views[f.session];
		const ws = liveSpace(f, v);
		if (!v || !ws) return;
		const label = spaceName(ws);
		const path = f.path ?? placeOf(v, ws) ?? undefined;
		if (label === f.label && path === f.path) return;
		if (out === favs) out = [...favs];
		out[i] = path ? { ...f, label, path } : { ...f, label };
	});
	return out;
}

/**
 * `path` is the space's folder (`placeOf`), kept to tell a reused space id apart.
 * With `view`, only a favorite that matches the space counts as set; adding one
 * replaces a hidden entry of the same id.
 */
export function toggleFavorite(
	favs: FavSpace[],
	session: string,
	ws: Workspace,
	path: string | null = null,
	view?: SessionView
): FavSpace[] {
	const sameId = (f: FavSpace) => f.session === session && f.workspaceId === ws.id;
	const has = favs.some((f) => sameId(f) && (!view || liveSpace(f, view)));
	if (has) return favs.filter((f) => !(sameId(f) && (!view || liveSpace(f, view))));
	const fav: FavSpace = { session, workspaceId: ws.id, label: spaceName(ws) };
	return [...favs.filter((f) => !sameId(f)), path ? { ...fav, path } : fav];
}

/** The favorite that matches the live space `ws` of `session`, if any. */
function matching(favs: FavSpace[], session: string, view: SessionView | undefined, ws: Workspace): FavSpace | undefined {
	return favs.find((f) => f.session === session && f.workspaceId === ws.id && (!view || liveSpace(f, view)));
}

/** A favorite whose work is not done: the space cannot be closed or its worktree removed. */
export function isLockedFav(favs: FavSpace[], session: string, view: SessionView | undefined, ws: Workspace): boolean {
	const f = matching(favs, session, view, ws);
	return !!f && !f.done;
}

/** `isLockedFav` for a space known only by id: the space itself when `view` has it,
 * otherwise the id alone (a view not loaded yet must not let a locked space be closed). */
export function isLockedSpaceId(favs: FavSpace[], session: string, view: SessionView | undefined, workspaceId: string): boolean {
	const ws = view?.workspaces.find((w) => w.id === workspaceId);
	return ws ? isLockedFav(favs, session, view, ws) : isLockedFav(favs, session, undefined, { id: workspaceId } as Workspace);
}

/** `null` when the space is not a favorite. */
export function isDoneFav(favs: FavSpace[], session: string, view: SessionView | undefined, ws: Workspace): boolean | null {
	const f = matching(favs, session, view, ws);
	return f ? !!f.done : null;
}

/** Same array when nothing changes; `done: false` drops the key. */
export function setFavDone(favs: FavSpace[], session: string, workspaceId: string, done: boolean): FavSpace[] {
	let out = favs;
	favs.forEach((f, i) => {
		if (f.session !== session || f.workspaceId !== workspaceId || !!f.done === done) return;
		if (out === favs) out = [...favs];
		const { done: _drop, ...rest } = f;
		out[i] = done ? { ...rest, done: true } : rest;
	});
	return out;
}

export function toggleFavoriteSession(favs: FavSession[], name: string): FavSession[] {
	return favs.some((f) => f.name === name)
		? favs.filter((f) => f.name !== name)
		: [...favs, { name, autoOpen: false }];
}

export function sortSessionsForPanel(list: SessionInfo[], favs: FavSession[]): SessionInfo[] {
	const fav = new Set(favs.map((f) => f.name));
	return [...list.filter((s) => fav.has(s.name)), ...list.filter((s) => !fav.has(s.name))];
}

export function autoOpenSessions(
	favs: FavSession[],
	list: SessionInfo[],
	openTabs: string[]
): string[] {
	const known = new Set(list.map((s) => s.name));
	const open = new Set(openTabs);
	return favs.filter((f) => f.autoOpen && known.has(f.name) && !open.has(f.name)).map((f) => f.name);
}
