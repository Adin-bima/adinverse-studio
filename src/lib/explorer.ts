import * as api from './api';
import { dragDelta } from './uiscale';
import { spaceRoot } from './paths';
import { toast } from './toast';
import type { DirChangedEvent, SessionView } from './types';

export type SpaceTarget = { title: string; root: string };

/** Root of the focused space in a session view: worktree checkout, else pane cwd. */
export function activeSpace(view: SessionView | null): SpaceTarget | null {
	if (!view) return null;
	const ws =
		view.workspaces.find((w) => w.id === view.focusedWorkspaceId) ??
		view.workspaces.find((w) => w.focused) ??
		null;
	if (!ws) return null;
	const root = spaceRoot(ws, view);
	return root ? { title: ws.label, root } : null;
}

type DirListener = (e: DirChangedEvent) => void;
const dirListeners = new Set<DirListener>();

/** Subscribe to `dir-changed`; returns the unsubscribe function. */
export function onDirChange(cb: DirListener): () => void {
	dirListeners.add(cb);
	return () => dirListeners.delete(cb);
}

/** Called once per backend `dir-changed` event. */
export function dirChanged(e: DirChangedEvent) {
	fileLists.delete(e.root);
	for (const cb of dirListeners) cb(e);
}

type FileList = { files: string[]; truncated: boolean };
const fileLists = new Map<string, { list: Promise<FileList>; at: number }>();
/** Only opened folders are watched, so a cached list also expires after a minute. */
const LIST_TTL_MS = 60_000;

/** Every file under `root` (max 50 000), cached until the root changes on disk. */
export function filesOf(root: string): Promise<FileList> {
	const hit = fileLists.get(root);
	if (hit && Date.now() - hit.at < LIST_TTL_MS) return hit.list;
	const list = api.fsListFiles(root);
	const entry = { list, at: Date.now() };
	fileLists.set(root, entry);
	list.catch(() => {
		if (fileLists.get(root) === entry) fileLists.delete(root);
	});
	return list;
}

/** Copies text; the clipboard API can be missing in some webviews, so fall back to execCommand. */
export async function copyText(text: string): Promise<boolean> {
	try {
		await navigator.clipboard.writeText(text);
		return true;
	} catch {
		const prev = document.activeElement as HTMLElement | null;
		const ta = document.createElement('textarea');
		ta.value = text;
		ta.setAttribute('readonly', '');
		ta.style.position = 'fixed';
		ta.style.opacity = '0';
		document.body.appendChild(ta);
		ta.select();
		let ok = false;
		try {
			ok = document.execCommand('copy');
		} catch {
			ok = false;
		}
		ta.remove();
		prev?.focus?.();
		return ok;
	}
}

export async function copyPath(path: string) {
	toast((await copyText(path)) ? 'Path disalin' : 'Gagal menyalin path');
}

const SAMPLE = 'abcdefghijklmnopqrstuvwxyz0123456789/-_.';
let canvas: HTMLCanvasElement | null = null;

/** Average character width of the element's font, in px. */
export function charWidth(el: Element): number {
	const cs = getComputedStyle(el);
	canvas ??= document.createElement('canvas');
	const ctx = canvas.getContext('2d');
	if (!ctx) return 7;
	ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
	const w = ctx.measureText(SAMPLE).width / SAMPLE.length;
	return w > 0 ? w : 7;
}

/**
 * Pointer drag on a resize handle. `edge` is the side of the panel the handle
 * sits on: dragging a left-edge handle to the left makes the panel wider.
 */
export function startDrag(
	e: PointerEvent,
	width: number,
	edge: 'left' | 'right',
	onWidth: (w: number) => void,
	scale = 1
) {
	const el = e.currentTarget as HTMLElement;
	const x0 = e.clientX;
	el.setPointerCapture(e.pointerId);
	const move = (m: PointerEvent) => onWidth(width + dragDelta(edge === 'left' ? x0 - m.clientX : m.clientX - x0, scale));
	const up = () => {
		el.removeEventListener('pointermove', move);
		el.removeEventListener('pointerup', up);
		el.removeEventListener('pointercancel', up);
	};
	el.addEventListener('pointermove', move);
	el.addEventListener('pointerup', up);
	el.addEventListener('pointercancel', up);
}

/** Arrow keys on a focused resize handle: 16 px per press, toward the arrow. */
export function keyResize(e: KeyboardEvent, width: number, edge: 'left' | 'right', onWidth: (w: number) => void) {
	const dir = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : 0;
	if (!dir) return;
	e.preventDefault();
	onWidth(width + (edge === 'left' ? -dir : dir) * 16);
}

/** Absolute path of `rel` (always `/`-separated) under `root`, in the root's own separator style. */
export function joinPath(root: string, rel: string): string {
	if (!rel) return root;
	const win = root.includes('\\') && !root.includes('/');
	const sep = win ? '\\' : '/';
	return root.replace(/[\\/]+$/, '') + sep + (win ? rel.replace(/\//g, '\\') : rel);
}
