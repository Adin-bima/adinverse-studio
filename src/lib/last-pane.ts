import { writable } from 'svelte/store';
import type { AgentStatus, Pane, SessionView } from './types';

export type PaneRef = { session: string; paneId: string };

/** The pane the user last worked in; mentions go here by default. */
export const lastActivePane = writable<PaneRef | null>(null);

/** A `pane_focused` change counts only when the user typed within this long before it. */
export const INPUT_WINDOW_MS = 1000;

let lastInputAt = -Infinity;
let current: PaneRef | null = null;
lastActivePane.subscribe((v) => (current = v));

const same = (a: PaneRef | null, b: PaneRef) => a?.session === b.session && a.paneId === b.paneId;

function set(ref: PaneRef) {
	if (!same(current, ref)) lastActivePane.set(ref);
}

/** The user typed in the GUI terminal of `session`, whose focused pane is `paneId`. */
export function setLastActiveFromInput(session: string, paneId: string | null, now = Date.now()) {
	lastInputAt = now;
	if (paneId) set({ session, paneId });
}

/** A mousedown focuses the pane herdr reports a moment later, not the one focused now. */
export const CLICK_WINDOW_MS = 500;
let pendingClick: { session: string; at: number } | null = null;

/**
 * Left click inside a session's terminal before the pane under it is known: keep the
 * currently focused pane for now, and adopt the next focus change within 500 ms.
 */
export function markPendingClick(session: string, focusedPaneId: string | null, now = Date.now()) {
	pendingClick = { session, at: now };
	if (focusedPaneId) set({ session, paneId: focusedPaneId });
}

/**
 * The pane a space shows: the focused pane of its active tab, else that tab's first pane.
 * Null when the view has no pane for the space.
 */
export function spacePane(view: SessionView | null, workspaceId: string): string | null {
	const ws = view?.workspaces.find((w) => w.id === workspaceId);
	if (!view || !ws) return null;
	const panes = view.panes.filter((p) => p.workspaceId === workspaceId && p.tabId === ws.activeTabId);
	return (panes.find((p) => p.focused) ?? panes[0])?.id ?? null;
}

/** A click on a pane, an agent row, a favorite or a palette entry that focuses `ref`. */
export function setLastActiveFromClick(ref: PaneRef) {
	set(ref);
}

/**
 * Focus moved to `ref` in herdr. Adopted only while the GUI window has focus and the
 * user typed here just before; focus changes made from another client are ignored.
 */
export function onPaneFocused(ref: PaneRef, windowFocused: boolean, now = Date.now()) {
	if (windowFocused && now - lastInputAt < INPUT_WINDOW_MS) set(ref);
}

const lastFocused = new Map<string, string | null>();

/** Feeds a session view in; calls `onPaneFocused` when its focused pane changed. */
export function trackViewFocus(view: SessionView, windowFocused: boolean, now = Date.now()) {
	const prev = lastFocused.get(view.name);
	lastFocused.set(view.name, view.focusedPaneId);
	if (pendingClick && now - pendingClick.at > CLICK_WINDOW_MS) pendingClick = null;
	if (view.focusedPaneId && prev !== undefined && prev !== view.focusedPaneId) {
		const ref = { session: view.name, paneId: view.focusedPaneId };
		if (pendingClick?.session === view.name) {
			pendingClick = null;
			set(ref);
		} else onPaneFocused(ref, windowFocused, now);
	}
	if (current?.session === view.name && !view.panes.some((p) => p.id === current!.paneId)) {
		lastActivePane.set(null);
	}
}

export function resetLastPane() {
	lastInputAt = -Infinity;
	pendingClick = null;
	lastFocused.clear();
	lastActivePane.set(null);
}

function findPane(ref: PaneRef, views: Record<string, SessionView>) {
	const view = views[ref.session];
	const pane = view?.panes.find((p) => p.id === ref.paneId);
	return view && pane ? { view, pane } : null;
}

export function paneLabel(
	ref: PaneRef,
	views: Record<string, SessionView>
): { name: string; status: AgentStatus; where: string } | null {
	const hit = findPane(ref, views);
	if (!hit) return null;
	const { view, pane } = hit;
	const inTab = view.panes.filter((p) => p.tabId === pane.tabId);
	const n = inTab.findIndex((p) => p.id === pane.id) + 1;
	const space = view.workspaces.find((w) => w.id === pane.workspaceId);
	const tab = view.tabs.find((t) => t.id === pane.tabId);
	return {
		name: pane.title || pane.agent || `pane ${n}`,
		status: pane.agentStatus,
		where: [view.name, space?.label ?? pane.workspaceId, tab?.label || `tab ${tab?.number ?? ''}`.trim()].join(' › ')
	};
}

/** Every pane of the open sessions, agent panes first, otherwise in view order. */
export function paneChoices(views: Record<string, SessionView>, openTabs: string[]): PaneRef[] {
	const all: { ref: PaneRef; pane: Pane }[] = [];
	for (const s of openTabs) {
		for (const pane of views[s]?.panes ?? []) all.push({ ref: { session: s, paneId: pane.id }, pane });
	}
	return [...all.filter((x) => x.pane.agent), ...all.filter((x) => !x.pane.agent)].map((x) => x.ref);
}
