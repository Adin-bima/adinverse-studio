import { get } from 'svelte/store';
import * as api from './api';
import type { Crop } from './crop';
import { paneAtCell } from './hittest';
import { activeSpace } from './explorer';
import { pendingJump, revealRequest, revealViewer, setExplorerOpen, explorerOpen, views, viewer } from './stores';
import { oscTarget, pathCandidates, routeFor, type PathRef } from './term-links';
import { toast } from './toast';
import { TABLE_EXT, openFile } from './viewer-state';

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

type Found = { root: string; rel: string; kind: 'file' | 'dir' | 'other' };

/**
 * The first candidate of a printed path that exists (pane folder, then space root), checked by
 * the backend's `fs_stat` under the root. A string is the reason there is none.
 */
async function resolve(session: string, ref: PathRef, at: CellRef | null): Promise<Found | string> {
	const space = activeSpace(get(views)[session] ?? null);
	if (!space) return 'Folder space tidak diketahui';
	const cands = pathCandidates(ref.path, paneForCell(session, at).cwd, space.root);
	if (cands.length === 0) return 'File di luar folder space';
	let why = 'File tidak ditemukan';
	for (const rel of cands) {
		// The root itself is always a folder.
		if (rel === '') return { root: space.root, rel, kind: 'dir' };
		try {
			return { root: space.root, rel, kind: await api.fsStat(space.root, rel) };
		} catch (e) {
			why = api.errorText(e);
		}
	}
	return why;
}

const joinAbs = (root: string, rel: string) => (rel ? `${root.replace(/[\\/]+$/, '')}/${rel}` : root);

/**
 * Hover title of a link: what a click does and the absolute path it resolves to, only when it is
 * inside the space root (same resolution as a click, so it never promises what a click refuses).
 */
export async function linkHint(session: string, at: CellRef | null, ref: PathRef): Promise<string> {
	const r = await resolve(session, ref, at);
	if (typeof r === 'string') return r;
	const abs = joinAbs(r.root, r.rel);
	if (r.kind === 'file') return `Buka di viewer\n${abs}`;
	if (r.kind === 'dir') return `Tampilkan di explorer\n${abs}`;
	return 'Bukan file biasa';
}

/** Hover title of an OSC 8 link. */
export async function oscHint(session: string, at: CellRef | null, uri: string): Promise<string> {
	const t = oscTarget(uri);
	if (t.kind === 'web') return `Buka di browser\n${t.url}`;
	if (t.kind === 'other') return 'Link tidak didukung';
	return linkHint(session, at, t);
}

/**
 * Opens a path printed in a terminal (untrusted text): resolved against the folder of the pane
 * it was printed in (else the focused pane), then the space root, kept inside the root and
 * checked by the backend. Files open in the viewer (line range selected), folders show in the
 * explorer; both are revealed in the tree. Never launches an external app.
 */
export async function openTerminalPath(session: string, hit: PathRef, at: CellRef | null = null): Promise<void> {
	const r = await resolve(session, hit, at);
	if (typeof r === 'string') return void toast(r);
	const route = routeFor(r.kind);
	if (!route.viewer && !route.reveal) return void toast('Bukan file biasa');
	if (route.viewer) {
		// Only a CodeView consumes the jump (markdown and tables render instead), so none is left pending.
		if (hit.line && !/\.(md|markdown)$/i.test(r.rel) && !TABLE_EXT.test(r.rel)) {
			const jump: { root: string; rel: string; line: number; lineEnd?: number } = { root: r.root, rel: r.rel, line: hit.line };
			if (hit.lineEnd) jump.lineEnd = hit.lineEnd;
			pendingJump.set(jump);
		} else pendingJump.set(null);
		viewer.update((s) => openFile(s, r.root, r.rel));
		revealViewer();
	}
	if (route.reveal) revealRequest.set({ root: r.root, rel: r.rel });
	// The tree (and with it the viewer) shows only while the explorer is open; it loads lazily.
	if (!get(explorerOpen)) setExplorerOpen(true);
}

/**
 * Opens an OSC 8 hyperlink from terminal output (untrusted). Only http(s) reaches the system
 * opener (through `openExternal`); `file://` goes to the viewer under the same root check as a
 * printed path; any other scheme is refused. Never hands a file URI to the OS.
 */
export async function openTerminalLink(session: string, uri: string, at: CellRef | null = null): Promise<void> {
	const t = oscTarget(uri);
	if (t.kind === 'web') return api.openExternal(t.url);
	if (t.kind === 'other') return void toast('Link tidak didukung');
	return openTerminalPath(session, t, at);
}
