import { derived, get, writable } from 'svelte/store';
import * as api from './api';
import type { LiveStatus, Persisted, PtySize, SessionInfo } from './api';
import { clampWidth } from './sidebar';
import type { SessionView } from './types';
import { EMPTY_VIEWER, setRatio, type ViewerState } from './viewer-state';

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
/** Right side: file tree panel and viewer widths, persisted. */
export const explorerOpen = writable(false);
export const treeWidth = writable(260);
export const viewerWidth = writable(520);
export const showIgnored = writable(false);
/** Mention settings, persisted. */
export const mentionIncludeLines = writable(false);
export const mentionFormat = writable<'path' | 'at'>('path');
/** Open files, session memory only. */
export const viewer = writable<ViewerState>(EMPTY_VIEWER);

/** A line to scroll to once its file is shown (from a terminal path like `a.ts:42`). */
export const pendingJump = writable<{ root: string; rel: string; line: number } | null>(null);

export const TREE_MIN = 180;
export const VIEWER_MIN = 280;

/** Panel width at least `min`, at most `max`; bad numbers give `fallback`. */
export function clampPanel(w: number, min: number, max: number, fallback: number): number {
	if (!Number.isFinite(w)) w = fallback;
	return Math.round(Math.max(min, Math.min(Math.max(min, max), w)));
}

export const defaultPrefs = (): Persisted => ({
	openTabs: [],
	active: null,
	collapsed: {},
	sidebarWidth: 250,
	sidebarOpen: true,
	colors: {},
	colorPaths: {},
	favoriteSpaces: [],
	favoriteSessions: [],
	seen: {},
	layouts: [],
	mirrored: false,
	explorerOpen: false,
	treeWidth: 260,
	viewerWidth: 520,
	showIgnored: false,
	viewerSplit: 'row',
	viewerRatio: 0.5,
	mentionIncludeLines: false,
	mentionFormat: 'path'
});

/** Everything saved in `state.json`, as last restored or updated. */
export const prefs = writable<Persisted>(defaultPrefs());
/** Agent change counters the user has already seen. */
export const seenMap = derived(prefs, ($p) => $p.seen ?? {});
let restored = false;
let saveTimer: ReturnType<typeof setTimeout> | undefined;
const SAVE_DEBOUNCE_MS = 300;

function saveNow() {
	clearTimeout(saveTimer);
	saveTimer = undefined;
	api.savePersisted(get(prefs)).catch((e) => console.error('save_persisted', e));
}

/** Merges `patch` into `prefs` and saves (debounced); nothing is saved before `restore`. */
export function updatePrefs(patch: Partial<Persisted>): void {
	prefs.update((p) => ({ ...p, ...patch }));
	if (!restored) return;
	clearTimeout(saveTimer);
	saveTimer = setTimeout(saveNow, SAVE_DEBOUNCE_MS);
}

export function restore(p: Persisted, list: SessionInfo[]) {
	prefs.set({ ...defaultPrefs(), ...p });
	sidebarOpen.set(p.sidebarOpen ?? true);
	sidebarWidth.set(clampWidth(p.sidebarWidth));
	collapsed.set(p.collapsed ?? {});
	explorerOpen.set(p.explorerOpen ?? false);
	treeWidth.set(clampPanel(p.treeWidth, TREE_MIN, 800, 260));
	viewerWidth.set(clampPanel(p.viewerWidth, VIEWER_MIN, 2000, 520));
	showIgnored.set(p.showIgnored ?? false);
	viewer.update((v) => setRatio({ ...v, split: p.viewerSplit === 'column' ? 'column' : 'row' }, p.viewerRatio ?? 0.5));
	mentionIncludeLines.set(p.mentionIncludeLines ?? false);
	mentionFormat.set(p.mentionFormat === 'at' ? 'at' : 'path');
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
	updatePrefs({
		openTabs: get(openTabs),
		active: get(active),
		collapsed: get(collapsed),
		sidebarWidth: get(sidebarWidth),
		sidebarOpen: get(sidebarOpen),
		explorerOpen: get(explorerOpen),
		treeWidth: get(treeWidth),
		viewerWidth: get(viewerWidth),
		showIgnored: get(showIgnored),
		viewerSplit: get(viewer).split,
		viewerRatio: get(viewer).ratio,
		mentionIncludeLines: get(mentionIncludeLines),
		mentionFormat: get(mentionFormat)
	});
}

/** Coalesces frequent changes (sidebar drag, collapse clicks) into one save. */
export function persistSoon() {
	persist();
}

/** Saves now if a debounced save is pending (window closing or hidden). */
export function flushPersist() {
	if (saveTimer !== undefined) saveNow();
}

export function setSidebarOpen(open: boolean) {
	sidebarOpen.set(open);
	persistSoon();
}

export function setSidebarWidth(w: number) {
	sidebarWidth.set(w);
	persistSoon();
}

export function setExplorerOpen(open: boolean) {
	explorerOpen.set(open);
	persistSoon();
}

export function setTreeWidth(w: number) {
	treeWidth.set(w);
	persistSoon();
}

export function setViewerWidth(w: number) {
	viewerWidth.set(w);
	persistSoon();
}

/** Split direction or ratio change: updates the viewer and saves the layout. */
export function setViewerLayout(f: (s: ViewerState) => ViewerState) {
	viewer.update(f);
	persistSoon();
}

export function setShowIgnored(show: boolean) {
	showIgnored.set(show);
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

/** Swaps the sidebar side (spec: Tukar sisi layout). Shortcut, tray and palette all call this. */
export function toggleMirror(): void {
	updatePrefs({ mirrored: !get(prefs).mirrored });
}
