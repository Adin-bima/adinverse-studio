import { placeMatches, placeOf } from './places';
import type { SessionView, Workspace } from './types';

export const SPACE_COLORS: readonly { name: string; token: string }[] = [
	{ name: 'Merah', token: '--space-c0' },
	{ name: 'Oranye', token: '--space-c1' },
	{ name: 'Kuning', token: '--space-c2' },
	{ name: 'Hijau', token: '--space-c3' },
	{ name: 'Toska', token: '--space-c4' },
	{ name: 'Biru', token: '--space-c5' },
	{ name: 'Ungu', token: '--space-c6' },
	{ name: 'Merah muda', token: '--space-c7' }
];

export function colorKey(session: string, ws: Workspace): string {
	return ws.worktree ? `repo:${ws.worktree.repoKey}` : `ws:${session}:${ws.id}`;
}

export function colorOf(
	colors: Record<string, number>,
	session: string,
	ws: Workspace
): number | null {
	const v = colors[colorKey(session, ws)];
	return typeof v === 'number' && v >= 0 && v < SPACE_COLORS.length ? v : null;
}

export type ColorPrefs = { colors: Record<string, number>; colorPaths: Record<string, string> };

/** Folder-checked key of a plain space: whether its saved folder no longer matches. */
function misplaced(
	key: string,
	colorPaths: Record<string, string>,
	views: Record<string, SessionView>
): boolean {
	if (!key.startsWith('ws:')) return false;
	const path = colorPaths[key];
	if (path === undefined) return false;
	const cut = key.lastIndexOf(':');
	const v = views[key.slice(3, cut)];
	const ws = v?.workspaces.find((w) => w.id === key.slice(cut + 1));
	return !!v && !!ws && !placeMatches(path, v, ws);
}

/**
 * Colors to show: a plain-space color is hidden while its space is in another
 * folder (a `cd`, or herdr reusing the id). Prefs keep it. Same object when
 * nothing is hidden.
 */
export function visibleColors(p: ColorPrefs, views: Record<string, SessionView>): Record<string, number> {
	const hide = Object.keys(p.colors).filter((k) => misplaced(k, p.colorPaths, views));
	if (hide.length === 0) return p.colors;
	const out = { ...p.colors };
	for (const k of hide) delete out[k];
	return out;
}

/**
 * A plain-space color saved without a folder gets one on its first look.
 * Nothing is ever dropped (see `visibleColors`). Same object when nothing changes.
 */
export function refreshColors(p: ColorPrefs, views: Record<string, SessionView>): ColorPrefs {
	let colorPaths = p.colorPaths;
	for (const key of Object.keys(p.colors)) {
		if (!key.startsWith('ws:') || colorPaths[key] !== undefined) continue;
		const cut = key.lastIndexOf(':');
		const v = views[key.slice(3, cut)];
		const ws = v?.workspaces.find((w) => w.id === key.slice(cut + 1));
		if (!v || !ws) continue;
		const place = placeOf(v, ws);
		if (!place) continue;
		if (colorPaths === p.colorPaths) colorPaths = { ...colorPaths };
		colorPaths[key] = place;
	}
	return colorPaths === p.colorPaths ? p : { colors: p.colors, colorPaths };
}
