import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { get } from 'svelte/store';
import { errorText } from './api';
import { actionItem, type PaletteItem } from './palette';
import { paneLabel } from './last-pane';
import { hasControl, sanitize, shellQuote } from './mention';
import { spacePath } from './menus';
import { isWindows } from './send';
import { sessions } from './stores';
import { toast } from './toast';
import type { Pane, SessionView } from './types';

export type RefTarget = {
	kind: 'pane' | 'space' | 'tab';
	session: string;
	socket: string | null;
	view: SessionView;
	workspaceId: string;
	tabId?: string;
	paneId?: string;
};

const MAX_PANES = 12;
const MAX_LABEL = 80;
const MAX_PATH = 1000;
// Zero-width and bidi format characters can disguise text in a pasted prompt.
const FORMAT_SRC = '\\u061c\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u2069\\ufeff';
const FORMAT_CHARS = new RegExp(`[${FORMAT_SRC}]`, 'g');
const HAS_ODD = new RegExp(`[${FORMAT_SRC}\\u2028\\u2029]`);
const LINE_BREAKS = /\r\n|[\n\r\t\u2028\u2029]/g;
const SAFE_ID = /^[\w:.-]+$/;

/** A label on one line: control and format bytes dropped, whitespace collapsed, at most 80 chars. */
export function oneLine(s: string | null | undefined, max = MAX_LABEL): string {
	const t = sanitize(s ?? '').replace(FORMAT_CHARS, '').replace(/\s+/g, ' ').trim();
	return t.length > max ? `${t.slice(0, max)}…` : t;
}

/** A label inside double quotes. */
const quoted = (s: string | null | undefined): string => oneLine(s).replace(/"/g, '\\"');

/** A path on one line, exact otherwise (inner spaces kept), capped at 1000 chars. */
function pathLine(s: string): string {
	const t = sanitize(s.replace(LINE_BREAKS, ' ')).replace(FORMAT_CHARS, '');
	return t.length > MAX_PATH ? `${t.slice(0, MAX_PATH)}…` : t;
}

/**
 * Shell prefix that points the herdr CLI at one session. `HERDR_SOCKET_PATH` wins over
 * `HERDR_SESSION` inside a herdr pane, so the socket is the reliable selector.
 * Returns '' when there is no usable socket; callers must then not emit commands.
 * On Windows the variable stays set in the shell afterwards; the reference ends with a reset line.
 */
export function sessionPrefix(socket: string | null, windows: boolean): string {
	if (!socket || hasControl(socket) || HAS_ODD.test(socket)) return '';
	if (windows) {
		// Always single-quoted: PowerShell does not expand anything inside.
		if (shellQuote(socket, true) === null) return '';
		return `$env:HERDR_SOCKET_PATH='${socket.replace(/'/g, "''")}'; `;
	}
	const q = shellQuote(socket, false);
	return q === null ? '' : `HERDR_SOCKET_PATH=${q} `;
}

export function readCommands(paneId: string, agent: boolean, prefix: string): string[] {
	const src = '--source recent-unwrapped --lines 120';
	return agent
		? [`${prefix}herdr agent get ${paneId}`, `${prefix}herdr agent read ${paneId} ${src}`]
		: [`${prefix}herdr pane read ${paneId} ${src}`];
}

export function sendCommands(paneId: string, agent: boolean, prefix: string): string[] {
	return agent
		? [`${prefix}herdr agent prompt ${paneId} '<pesan>' --wait --timeout 120000`]
		: [`${prefix}herdr pane run ${paneId} '<perintah>'`];
}

function paneName(view: SessionView, pane: Pane): string {
	const hit = paneLabel({ session: view.name, paneId: pane.id }, { [view.name]: view });
	return quoted(pane.label || hit?.name || pane.id);
}

function listedPanes(t: RefTarget): Pane[] {
	const { view } = t;
	if (t.kind === 'pane') return view.panes.filter((p) => p.id === t.paneId);
	if (t.kind === 'tab') return view.panes.filter((p) => p.tabId === t.tabId);
	return view.panes.filter((p) => p.workspaceId === t.workspaceId);
}

export function agentReference(t: RefTarget, variant: 'read' | 'send', windows: boolean): string {
	const { view } = t;
	const prefix = sessionPrefix(t.socket, windows);
	const ws = view.workspaces.find((w) => w.id === t.workspaceId);
	const all = listedPanes(t);
	const shown = all.slice(0, MAX_PANES);
	const lines = ['Referensi herdr / herdr reference', `Session: ${oneLine(t.session)}`];
	const folder = ws ? spacePath(view, ws) : null;
	lines.push(`Space: ${t.workspaceId} "${quoted(ws?.label)}" · Folder: ${folder ? pathLine(folder) : '-'}`);
	if (t.kind !== 'space' && t.tabId) {
		const tab = view.tabs.find((x) => x.id === t.tabId);
		lines.push(`Tab: ${t.tabId} "${quoted(tab?.label || `Tab ${tab?.number ?? ''}`.trim())}"`);
	}
	for (const p of shown) {
		lines.push(`Pane: ${p.id} "${paneName(view, p)}" · agent: ${oneLine(p.agent) || '-'} · status: ${oneLine(p.agentStatus)}`);
	}
	if (all.length > shown.length) {
		const n = all.length - shown.length;
		lines.push(`… dan ${n} pane lain / and ${n} more`);
	}
	lines.push(
		variant === 'read'
			? 'Mode: baca saja — jangan kirim input / read only — do not send input'
			: 'Mode: bisa kirim — kirim hanya bila diminta / may send — only when asked'
	);
	lines.push('Perintah / Commands:');
	// Ids repeat across sessions: without a socket prefix a command would hit the wrong pane.
	const idsOk = SAFE_ID.test(t.workspaceId) && shown.every((p) => SAFE_ID.test(p.id));
	if (!prefix || !idsOk) {
		lines.push('Session tidak bisa dipilih otomatis — jangan jalankan perintah di bawah');
		return lines.join('\n');
	}
	lines.push(`${prefix}herdr workspace get ${t.workspaceId}`);
	lines.push(`${prefix}herdr pane list --workspace ${t.workspaceId}`);
	for (const p of shown) lines.push(...readCommands(p.id, !!p.agent, prefix));
	if (variant === 'send') for (const p of shown) lines.push(...sendCommands(p.id, !!p.agent, prefix));
	if (windows) lines.push('Remove-Item Env:HERDR_SOCKET_PATH');
	return lines.join('\n');
}

/** One reference per space, in the given order, separated by a blank line. */
export function spacesReference(
	t: Omit<RefTarget, 'kind' | 'workspaceId'>,
	workspaceIds: string[],
	variant: 'read' | 'send',
	windows: boolean
): string {
	return workspaceIds
		.map((workspaceId) => agentReference({ ...t, kind: 'space', workspaceId }, variant, windows))
		.join('\n\n');
}

export async function copySpacesRef(
	session: string,
	view: SessionView,
	workspaceIds: string[],
	variant: 'read' | 'send'
): Promise<void> {
	const socket = get(sessions).find((s) => s.name === session)?.socket ?? null;
	try {
		await writeText(spacesReference({ session, socket, view }, workspaceIds, variant, isWindows()));
		toast(`Referensi ${workspaceIds.length} space disalin`);
	} catch (e) {
		toast(errorText(e));
	}
}

/** Several ids, one per line. */
export async function copyIds(ids: string[]): Promise<void> {
	try {
		await writeText(ids.join('\n'));
		toast(`${ids.length} ID disalin`);
	} catch (e) {
		toast(errorText(e));
	}
}

export async function copyId(id: string): Promise<void> {
	try {
		await writeText(id);
		toast(`ID disalin: ${id}`);
	} catch (e) {
		toast(errorText(e));
	}
}

export async function copyAgentRef(
	t: Omit<RefTarget, 'socket'>,
	variant: 'read' | 'send'
): Promise<void> {
	const socket = get(sessions).find((s) => s.name === t.session)?.socket ?? null;
	try {
		await writeText(agentReference({ ...t, socket }, variant, isWindows()));
		toast('Referensi agent disalin');
	} catch (e) {
		toast(errorText(e));
	}
}

/** Palette entries for the focused pane / space of `session`; a toast when nothing is focused. */
export function refPaletteItems(session: string | null, view: SessionView | null): PaletteItem[] {
	const pane = view?.panes.find((p) => p.id === view.focusedPaneId) ?? null;
	const ws = view?.workspaces.find((w) => w.id === (pane?.workspaceId ?? view.focusedWorkspaceId)) ?? null;
	const none = () => toast('Tidak ada pane yang aktif');
	const ref = (variant: 'read' | 'send') => () => {
		if (!session || !view || !pane || !ws) return none();
		return copyAgentRef(
			{ kind: 'pane', session, view, workspaceId: ws.id, tabId: pane.tabId, paneId: pane.id },
			variant
		);
	};
	return [
		actionItem('copyPaneId', 'Salin ID pane', () => (pane ? copyId(pane.id) : none())),
		actionItem('copySpaceId', 'Salin ID space', () => (ws ? copyId(ws.id) : none())),
		actionItem('agentRef.read', 'Salin referensi untuk agent (baca saja)', ref('read')),
		actionItem('agentRef.send', 'Salin referensi untuk agent (bisa kirim)', ref('send'))
	];
}
