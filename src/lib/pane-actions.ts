import { renameParams } from './rename';
import type { Pane } from './types';

/** Name shown for a pane: its label, agent title, agent, then id. */
export const paneName = (p: Pane): string => p.label ?? p.title ?? p.agent ?? p.id;

const PASTE_START = '\x1b[200~';
const PASTE_END = '\x1b[201~';

/**
 * Clipboard text as the terminal would send it: line breaks as CR, wrapped
 * in bracketed paste markers when the program turned that mode on. An end
 * marker inside the text is dropped so it cannot end the paste early.
 */
export function pasteData(text: string, bracketed: boolean): string {
	const body = text.replace(/\r?\n/g, '\r');
	if (!bracketed) return body;
	return PASTE_START + body.split(PASTE_END).join('') + PASTE_END;
}

/** Text of a `pane.read` result (`{ type: 'pane_read', read: { text } }`). */
export function readText(result: unknown): string {
	if (typeof result === 'string') return result;
	if (!result || typeof result !== 'object') return '';
	const r = result as { read?: { text?: unknown }; text?: unknown };
	const text = r.read?.text ?? r.text;
	return typeof text === 'string' ? text : '';
}

/** `pane.move` destination for a "Pindah ke" menu id; null for other ids. */
export function moveDestination(id: string, pane: Pane): Record<string, unknown> | null {
	if (id === 'move:newTab') return { type: 'new_tab', workspace_id: pane.workspaceId };
	if (id === 'move:newSpace') return { type: 'new_workspace' };
	if (id.startsWith('move:tab:')) {
		return { type: 'tab', tab_id: id.slice('move:tab:'.length), split: 'right' };
	}
	return null;
}

type KeyLike = Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey' | 'altKey' | 'metaKey'>;

/** Shift+F10 or the menu key: opens the menu of the focused pane. */
export function isMenuKey(e: KeyLike): boolean {
	if (e.ctrlKey || e.altKey || e.metaKey) return false;
	return e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey);
}

/**
 * `pane.rename` params for the text typed in the rename field, or null when
 * nothing changes. Compared against herdr's own label, not the shown title;
 * an empty field resets to herdr's automatic name (`label: null`).
 */
export function paneRenameChange(pane: Pane, input: string): Record<string, unknown> | null {
	const params = renameParams('pane', pane.id, input);
	return params.label === (pane.label ?? null) ? null : params;
}

const PLAIN_SHELLS = new Set([
	'sh',
	'bash',
	'rbash',
	'zsh',
	'fish',
	'dash',
	'ash',
	'ksh',
	'mksh',
	'csh',
	'tcsh',
	'elvish',
	'xonsh',
	'nu',
	'busybox',
	'pwsh',
	'powershell',
	'cmd'
]);

/** Shell name of one path or program token: basename, no login `-`, no quotes, no `.exe`. */
function shellBase(token: string): string {
	const base = token.trim().replace(/^["']|["']$/g, '').split(/[\\/]/).pop() ?? '';
	return base.replace(/^-/, '').replace(/\.exe$/i, '').toLowerCase();
}

/**
 * True for an interactive shell. herdr's `foreground_processes[].name` is a
 * bare process name (`zsh`, `-zsh` for a login shell), but a full path
 * (`/bin/bash`, `C:\Windows\System32\cmd.exe`) or a command line
 * (`/bin/bash -l`, `-bash --login`) is read too. A Windows path (has a
 * backslash) may hold spaces, so it is cut after the first `.exe`, or taken
 * whole; anything else is cut at the first space, so an argument such as
 * `vim /etc/zsh` never decides.
 */
export function isPlainShell(name: string): boolean {
	const text = name.trim();
	if (!text) return false;
	const program = text.includes('\\')
		? (text.match(/^(.*?\.exe)(?=["'\s]|$)/i)?.[1] ?? text)
		: text.split(/\s+/)[0];
	return PLAIN_SHELLS.has(shellBase(program));
}

/**
 * Whether a `pane.process_info` result shows a program that can take a mouse
 * click: some foreground process other than a plain shell. Unknown or empty
 * answers count as no, so nothing lands at a shell prompt.
 */
export function foregroundTakesMouse(result: unknown): boolean {
	const info = (result as { process_info?: { foreground_processes?: unknown } } | null)
		?.process_info;
	const procs = Array.isArray(info?.foreground_processes) ? info.foreground_processes : [];
	const names = procs
		.map((p) => (p && typeof p === 'object' ? (p as { name?: unknown }).name : undefined))
		.filter((n): n is string => typeof n === 'string');
	return names.some((n) => !isPlainShell(n));
}
