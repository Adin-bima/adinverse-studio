import { writable } from 'svelte/store';
import { actionItem, type PaletteItem } from './palette';

export type AgentStatus = 'installed' | 'missing' | 'notFound' | 'manual';

export type AgentState = {
	id: string;
	label: string;
	status: AgentStatus;
	via: 'cli' | 'file' | 'none';
	detail: string;
	snippet: string;
	error: string | null;
};

export type McpAgents = {
	command: string;
	note: string | null;
	blocked: boolean;
	agents: AgentState[];
};

export type Change = { id: string; install: boolean };
export type ChangeResult = { id: string; ok: boolean; message: string };

/** Whether the "Pasang MCP" dialog is open. */
export const mcpInstallOpen = writable(false);

export const STATUS_TEXT: Record<AgentStatus, string> = {
	installed: 'Terpasang',
	missing: 'Belum',
	notFound: 'Tidak ditemukan',
	manual: 'Perlu manual'
};

/** Only agents the app can change get a usable checkbox. Without a usable command
 * (`blocked`) nothing can be installed, but installed rows can still be removed. */
export function canToggle(a: AgentState, blocked = false): boolean {
	return a.status === 'installed' || (!blocked && a.status === 'missing');
}

/** Checkbox start state: what is installed now. */
export function initialChecked(agents: AgentState[]): Record<string, boolean> {
	return Object.fromEntries(agents.map((a) => [a.id, a.status === 'installed']));
}

/** Install what is checked but not installed, remove what is installed but unchecked. */
export function planChanges(agents: AgentState[], checked: Record<string, boolean>, blocked = false): Change[] {
	const out: Change[] = [];
	for (const a of agents) {
		if (!canToggle(a, blocked)) continue;
		const want = checked[a.id] ?? false;
		const has = a.status === 'installed';
		if (want !== has) out.push({ id: a.id, install: want });
	}
	return out;
}

/** Results by agent id. */
export function resultsById(results: ChangeResult[]): Record<string, ChangeResult> {
	return Object.fromEntries(results.map((r) => [r.id, r]));
}

/** The snippet is offered for manual rows and rows whose apply failed. */
export function showSnippet(a: AgentState, result?: ChangeResult): boolean {
	return a.status === 'manual' || (result !== undefined && !result.ok);
}

/** After re-detecting, keep the user's choice only for rows whose state did not change. */
export function mergeChecked(
	prev: AgentState[],
	next: AgentState[],
	checked: Record<string, boolean>
): Record<string, boolean> {
	const before = new Map(prev.map((a) => [a.id, a.status]));
	const fresh = initialChecked(next);
	for (const a of next) {
		if (before.get(a.id) === a.status && a.id in checked && canToggle(a)) fresh[a.id] = checked[a.id];
	}
	return fresh;
}

export function mcpPaletteCommands(open: () => void): PaletteItem[] {
	return [actionItem('mcp.install', 'Pasang MCP ke agent…', open)];
}
