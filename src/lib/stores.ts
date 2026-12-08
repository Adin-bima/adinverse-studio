import { derived, get, writable } from 'svelte/store';
import * as api from './api';
import type { LiveStatus, Persisted, PtySize, SessionInfo } from './api';
import { terminalMinimized, toggleHidden, viewerHiddenEff } from './panels';
import { clampWidth } from './sidebar';
import { withMode, type SidebarMode } from './studio-mode';
import { parseGroupSort, withGroupSort, type SortMode } from './space-sort';
import { toast } from './toast';
import type { SessionView } from './types';
import { EMPTY_VIEWER, setRatio, type ViewerState } from './viewer-state';
import { isLinux, normalizeRenderMode, normalizeSmoothScroll } from './settings';
import { queuePanelOpen } from './queue';
import { setFavDone } from './favorites';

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
/** Settings dialog shown. */
export const settingsOpen = writable(false);
/** Render mode the app started with; differs from the saved one after a change until restart. */
export const renderModeAtLaunch = writable<string | null>(null);
/** Open files, session memory only. */
export const viewer = writable<ViewerState>(EMPTY_VIEWER);
/** Terminal shrunk to a strip, persisted; effective only while a viewer tab is open. */
export const terminalMinPref = writable(false);
export const viewerTabCount = derived(viewer, ($v) => $v.groups.reduce((n, g) => n + g.tabs.length, 0));
export const terminalMin = derived([terminalMinPref, viewerTabCount], ([$p, $n]) => terminalMinimized($p, $n));

/** Viewer collapsed so the terminal takes the full width, persisted; effective only while tabs exist. */
export const viewerHiddenPref = writable(false);
export const viewerHidden = derived([viewerHiddenPref, viewerTabCount], ([$p, $n]) => viewerHiddenEff($p, $n));

export function setTerminalPref(v: boolean): void {
	terminalMinPref.set(v);
	updatePrefs({ terminalMinimized: v });
}

export function setViewerHiddenPref(v: boolean): void {
	viewerHiddenPref.set(v);
	updatePrefs({ viewerHidden: v });
}

function toggleSide(side: 'terminal' | 'viewer'): void {
	const next = toggleHidden(side, { terminal: get(terminalMinPref), viewer: get(viewerHiddenPref) });
	if (next.terminal !== get(terminalMinPref)) setTerminalPref(next.terminal);
	if (next.viewer !== get(viewerHiddenPref)) setViewerHiddenPref(next.viewer);
}

export function toggleTerminal(): void {
	if (get(viewerTabCount) === 0) {
		toast('Buka file di penampil dulu');
		return;
	}
	toggleSide('terminal');
}

export function toggleViewer(): void {
	if (get(viewerTabCount) === 0) {
		toast('Belum ada file terbuka');
		return;
	}
	// Showing the viewer needs the explorer column open, as when a file is opened.
	if (!get(explorerOpen)) {
		setExplorerOpen(true);
		if (get(viewerHiddenPref)) setViewerHiddenPref(false);
		return;
	}
	toggleSide('viewer');
}

/** A file was opened: a hidden viewer shows again. */
export function revealViewer(): void {
	if (get(viewerHiddenPref)) setViewerHiddenPref(false);
}

/** A line to scroll to once its file is shown (from a terminal path like `a.ts:42`). */
export const pendingJump = writable<{ root: string; rel: string; line: number; lineEnd?: number } | null>(null);

/** A file or folder to show in the tree (from a terminal link); the tree for `root` consumes it. */
export const revealRequest = writable<{ root: string; rel: string } | null>(null);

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
	mentionFormat: 'path',
	groupSort: {},
	sidebarMode: {},
	terminalMinimized: false,
	viewerHidden: false,
	uiZoom: 1,
	viewerZoom: 1,
	renderMode: 'default',
	terminalRenderer: 'auto',
	smoothScroll: false,
	formatOnSave: false
});

/** Everything saved in `state.json`, as last restored or updated. */
export const prefs = writable<Persisted>(defaultPrefs());
/** Agent change counters the user has already seen. */
export const seenMap = derived(prefs, ($p) => $p.seen ?? {});
let restored = false;
let saveTimer: ReturnType<typeof setTimeout> | undefined;
const SAVE_DEBOUNCE_MS = 300;

function saveNow(): Promise<void> {
	clearTimeout(saveTimer);
	saveTimer = undefined;
	return api.savePersisted(get(prefs)).then(
		() => undefined,
		(e) => console.error('save_persisted', e)
	);
}

/** Tells the backend (Linux only) about the smooth scroll pref; failures are not worth surfacing. */
function pushSmoothScroll(v: unknown): void {
	if (isLinux()) void api.setSmoothScroll(normalizeSmoothScroll(v)).catch(() => {});
}

/** Merges `patch` into `prefs` and saves (debounced); nothing is saved before `restore`. */
export function updatePrefs(patch: Partial<Persisted>): void {
	prefs.update((p) => ({ ...p, ...patch }));
	if (patch.smoothScroll !== undefined) pushSmoothScroll(patch.smoothScroll);
	if (!restored) return;
	clearTimeout(saveTimer);
	saveTimer = setTimeout(() => void saveNow(), SAVE_DEBOUNCE_MS);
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
	// Viewer tabs are not persisted, so the pref only lives within a session.
	terminalMinPref.set(false);
	if (p.terminalMinimized) updatePrefs({ terminalMinimized: false });
	viewerHiddenPref.set(false);
	if (p.viewerHidden) updatePrefs({ viewerHidden: false });
	pushSmoothScroll(p.smoothScroll);
	renderModeAtLaunch.update((m) => m ?? normalizeRenderMode(p.renderMode));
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
	if (saveTimer !== undefined) void saveNow();
}

/** An agent finished the favorite `workspaceId` of `session`: mark it done and save at once,
 * so a hook checking `favorite status` right after the agent's `mark_done` sees it. */
export function markFavoriteDone(session: string, workspaceId: string): void {
	const cur = get(prefs).favoriteSpaces;
	const next = setFavDone(cur, session, workspaceId, true);
	if (next === cur) return;
	updatePrefs({ favoriteSpaces: next });
	flushPersist();
}

/** Like `flushPersist`, settled once the save is written (a restart must not outrun it). */
export async function flushPersistAsync(): Promise<void> {
	if (saveTimer !== undefined) await saveNow();
}

/** Writes pending prefs, then restarts the app. */
export async function restartApp(): Promise<void> {
	await flushPersistAsync();
	await api.appRestart();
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

/** Sidebar sort of one group (GUI view only); "herdr" removes the entry. */
export function setGroupSort(session: string, key: string, mode: SortMode) {
	updatePrefs({ groupSort: withGroupSort(parseGroupSort(get(prefs).groupSort), session, key, mode) });
}

/** Sidebar mode of one session; "default" removes the entry. */
export function setSidebarMode(session: string, mode: SidebarMode) {
	updatePrefs({ sidebarMode: withMode(get(prefs).sidebarMode ?? {}, session, mode) });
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
	// The queue panel covers the terminal; choosing a session tab must show it.
	queuePanelOpen.set(false);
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
