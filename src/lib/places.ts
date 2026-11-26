import type { SessionView, Workspace } from './types';

const trim = (p: string) => (p.length > 1 && p.endsWith('/') ? p.slice(0, -1) : p);

/**
 * Folder that identifies a space across herdr restarts (herdr may give a
 * workspace id to another space): its checkout, or else the folder of its
 * focused (or first) pane. Null when unknown.
 */
export function placeOf(view: SessionView, ws: Workspace): string | null {
	if (ws.worktree) return ws.worktree.checkoutPath;
	const panes = (view.panes ?? []).filter((p) => p.workspaceId === ws.id);
	const focused = panes.find((p) => p.id === view.focusedPaneId) ?? panes.find((p) => p.focused);
	return focused?.cwd ?? panes.find((p) => p.cwd)?.cwd ?? null;
}

/**
 * Whether `ws` is still the space stored with `path`. A checkout must match
 * exactly; a plain space matches only when one of its panes is in exactly that
 * folder (a folder above or below is another place: otherwise a space saved at
 * $HOME would match every space under it). Without any pane folder the answer
 * is yes, so a transient view never drops anything.
 */
export function placeMatches(path: string, view: SessionView, ws: Workspace): boolean {
	if (ws.worktree) return ws.worktree.checkoutPath === path;
	const cwds = (view.panes ?? [])
		.filter((p) => p.workspaceId === ws.id && p.cwd)
		.map((p) => p.cwd as string);
	if (cwds.length === 0) return true;
	const want = trim(path);
	return cwds.some((c) => trim(c) === want);
}
