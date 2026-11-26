import { get, writable } from 'svelte/store';
import * as api from './api';
import type { LiveStatus, Persisted, PtySize, SessionInfo } from './api';
import { clampWidth } from './sidebar';
import type { SessionView } from './types';

export type TabStatus = { status: LiveStatus; message?: string };

/** Every herdr session, as of the last `listSessions`. */
export const sessions = writable<SessionInfo[]>([]);
/** Sessions the user opened as GUI tabs, in tab order. */
export const openTabs = writable<string[]>([]);
export const active = writable<string | null>(null);
export const views = writable<Record<string, SessionView>>({});
export const statuses = writable<Record<string, TabStatus>>({});
/** PTY size each session's `layoutArea` is expressed in, from the backend. */
export const ptySizes = writable<Record<string, PtySize | null>>({});
/** The "+ Session" panel, shown on demand and whenever there is no tab. */
export const panelOpen = writable(false);
/** Sidebar state, persisted (debounced) with the tabs. */
export const sidebarOpen = writable(true);
export const sidebarWidth = writable(250);
/** Per session: collapsed group keys (`repoKey`, or "" for "Space lain"). */
export const collapsed = writable<Record<string, string[]>>({});

let persisted: Persisted = {
	openTabs: [],
	active: null,
	collapsed: {},
	sidebarWidth: 250,
	sidebarOpen: true
};
let restored = false;

export function restore(p: Persisted, list: SessionInfo[]) {
	persisted = p;
	sidebarOpen.set(p.sidebarOpen ?? true);
	sidebarWidth.set(clampWidth(p.sidebarWidth));
	collapsed.set(p.collapsed ?? {});
	sessions.set(list);
	const known = new Set(list.map((s) => s.name));
	const tabs = p.openTabs.filter((n) => known.has(n));
	statuses.set(Object.fromEntries(list.map((s) => [s.name, { status: s.status }])));
	openTabs.set(tabs);
	restored = true;
	activate(p.active && tabs.includes(p.active) ? p.active : (tabs[0] ?? null));
}

export function persist() {
	if (!restored) return;
	clearTimeout(saveTimer);
	saveTimer = undefined;
	persisted = {
		...persisted,
		openTabs: get(openTabs),
		active: get(active),
		collapsed: get(collapsed),
		sidebarWidth: get(sidebarWidth),
		sidebarOpen: get(sidebarOpen)
	};
	api.savePersisted(persisted).catch((e) => console.error('save_persisted', e));
}

let saveTimer: ReturnType<typeof setTimeout> | undefined;

/** Coalesces frequent changes (sidebar drag, collapse clicks) into one save. */
export function persistSoon() {
	clearTimeout(saveTimer);
	saveTimer = setTimeout(() => {
		saveTimer = undefined;
		persist();
	}, 400);
}

/** Saves now if a debounced save is pending (window closing or hidden). */
export function flushPersist() {
	if (saveTimer !== undefined) persist();
}

export function setSidebarOpen(open: boolean) {
	sidebarOpen.set(open);
	persistSoon();
}

export function setSidebarWidth(w: number) {
	sidebarWidth.set(w);
	persistSoon();
}

export function toggleCollapsed(session: string, key: string) {
	collapsed.update((m) => {
		const cur = m[session] ?? [];
		const next = cur.includes(key) ? cur.filter((k) => k !== key) : [...cur, key];
		return { ...m, [session]: next };
	});
	persistSoon();
}

export function setStatus(name: string, s: TabStatus) {
	statuses.update((m) => ({ ...m, [name]: s }));
}

export function openTab(name: string) {
	// A reopened tab starts from the listed status, like at startup.
	const listed = get(sessions).find((s) => s.name === name);
	if (listed && !get(statuses)[name]) setStatus(name, { status: listed.status });
	if (!get(openTabs).includes(name)) openTabs.update((t) => [...t, name]);
	activate(name);
	panelOpen.set(false);
}

export function activate(name: string | null) {
	active.set(name);
	api.setActiveSession(name).catch((e) => console.error('set_active_session', e));
	persist();
}

export function closeTab(name: string) {
	const tabs = get(openTabs);
	const i = tabs.indexOf(name);
	if (i < 0) return;
	const rest = tabs.filter((t) => t !== name);
	openTabs.set(rest);
	views.update(({ [name]: _gone, ...keep }) => keep);
	ptySizes.update(({ [name]: _gone, ...keep }) => keep);
	statuses.update(({ [name]: _gone, ...keep }) => keep);
	api.detach(name).catch((e) => console.error('detach', e));
	if (get(active) === name) activate(rest[Math.min(i, rest.length - 1)] ?? null);
	else persist();
}

export function stepTab(delta: number) {
	const tabs = get(openTabs);
	if (tabs.length === 0) return;
	const i = tabs.indexOf(get(active) ?? '');
	activate(tabs[(i + delta + tabs.length) % tabs.length]);
}

export async function refreshSessions(): Promise<SessionInfo[]> {
	const list = await api.listSessions();
	sessions.set(list);
	// A tab that never attached only knows its status from the list.
	statuses.update((m) => {
		const next = { ...m };
		for (const s of list) {
			const cur = next[s.name];
			if (!cur || cur.status === 'running' || cur.status === 'stopped') {
				next[s.name] = { status: s.status };
			}
		}
		return next;
	});
	return list;
}
