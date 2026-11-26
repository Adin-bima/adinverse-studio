import { get } from 'svelte/store';
import * as api from './api';
import type { Crop } from './crop';
import { paneAtCell } from './hittest';
import { activeSpace } from './explorer';
import { pendingJump, setExplorerOpen, explorerOpen, views, viewer } from './stores';
import { absPath, relInRoot, type PathHit } from './term-links';
import { toast } from './toast';
import { openFile } from './viewer-state';

/** A PTY cell of a session's terminal and the crop it was measured with. */
export type CellRef = { col: number; row: number; crop: Crop };

/**
 * The pane under a terminal cell, from the pane hit-test. When the layout belongs to
 * another client (or the cell is on a border), the focused pane stands in: `exact` false.
 */
export function paneForCell(session: string, at: CellRef | null): { paneId: string | null; cwd: string | null; exact: boolean } {
	const view = get(views)[session] ?? null;
	if (!view) return { paneId: null, cwd: null, exact: false };
	const hit = at
		? paneAtCell(view.layout ?? null, view.focusedPaneId, at.col, at.row, at.crop)
		: { paneId: view.focusedPaneId, exact: false };
	const exact = hit.exact;
	const id = hit.paneId ?? view.focusedPaneId;
	const pane = view.panes.find((p) => p.id === id) ?? null;
	return { paneId: pane?.id ?? null, cwd: pane?.cwd ?? null, exact: exact && !!pane };
}

/** What a link will open, for the hover title: the resolved absolute path. */
export function previewPath(session: string, at: CellRef | null, hit: PathHit): string {
	const space = activeSpace(get(views)[session] ?? null);
	if (!space) return 'Folder space tidak diketahui';
	const cwd = paneForCell(session, at).cwd;
	const abs = absPath(hit.path, cwd, space.root);
	// Same test as a click, so the title never promises a file the click would refuse.
	return abs !== null && relInRoot(hit.path, cwd, space.root) !== null ? abs : 'File di luar folder space';
}

/**
 * Opens a path printed in a terminal (untrusted text) in the viewer: resolved against the
 * folder of the pane it was printed in (else the focused pane), kept inside the space root, and checked by the backend before use.
 */
export async function openTerminalPath(session: string, hit: PathHit, at: CellRef | null = null): Promise<void> {
	const view = get(views)[session] ?? null;
	const space = activeSpace(view);
	if (!view || !space) return void toast('Folder space tidak diketahui');
	const cwd = paneForCell(session, at).cwd;
	const rel = relInRoot(hit.path, cwd, space.root);
	if (rel === null || rel === '') return void toast('File di luar folder space');
	try {
		const kind = await api.fsStat(space.root, rel);
		if (kind !== 'file') return void toast(kind === 'dir' ? 'Itu folder, bukan file' : 'Bukan file biasa');
	} catch (e) {
		return void toast(api.errorText(e));
	}
	// Only a CodeView consumes the jump (markdown renders instead), so none is left pending.
	if (hit.line && !/\.(md|markdown)$/i.test(rel)) pendingJump.set({ root: space.root, rel, line: hit.line });
	else pendingJump.set(null);
	viewer.update((s) => openFile(s, space.root, rel));
	if (!get(explorerOpen)) setExplorerOpen(true);
}
