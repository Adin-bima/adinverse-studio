import { get } from 'svelte/store';
import { isLayoutNode, PRESETS, type LayoutNode } from './layouts';
import { focusSpace, jumpToAgent } from './navigate';
import { applyLayout, closePane, paneCall as call, splitPane, zoomPane } from './pane-commands';
import type { PaletteHandlers } from './palette';
import { confirmStopSession } from './session-actions';
import { activate, active, prefs, setSidebarOpen, sidebarOpen, toggleMirror, updatePrefs, views } from './stores';
import { toast } from './toast';
import type { Pane, SessionView } from './types';

function current(): { session: string; view: SessionView; pane: Pane | null } | null {
	const session = get(active);
	const view = session ? get(views)[session] : undefined;
	if (!session || !view) return null;
	return { session, view, pane: view.panes.find((p) => p.id === view.focusedPaneId) ?? null };
}

/** Runs `fn` with the focused pane of the active session, or says there is none. */
function withPane(fn: (c: { session: string; view: SessionView; pane: Pane }) => void | Promise<void>) {
	const c = current();
	if (!c?.pane) {
		toast('Tidak ada pane yang aktif');
		return;
	}
	return fn({ ...c, pane: c.pane });
}

function applyTree(tree: LayoutNode) {
	withPane(({ session, pane }) => applyLayout(session, pane, tree));
}

/** Palette handlers that reuse the app's own actions; `ui` covers what lives in components. */
export function paletteHandlers(ui: { newSpace: () => void; newWorktree: () => void; newTeam: () => void }): PaletteHandlers {
	return {
		focusSpace: (session, id) => {
			if (get(active) !== session) activate(session);
			focusSpace(session, id);
		},
		jumpToAgent: (session, workspaceId, paneId) => jumpToAgent({ session, workspaceId, paneId }),
		openSession: (session) => activate(session),
		focusTab: (session, tabId) => call(session, 'tab.focus', { tab_id: tabId }),
		newSpace: ui.newSpace,
		newWorktree: ui.newWorktree,
		newTeam: ui.newTeam,
		newTab: () => {
			const c = current();
			const ws = c?.view.focusedWorkspaceId;
			if (c && ws) return call(c.session, 'tab.create', { workspace_id: ws, focus: true });
			toast('Tidak ada space yang aktif');
		},
		splitRight: () => withPane(({ session, pane }) => void splitPane(session, pane, 'right')),
		splitDown: () => withPane(({ session, pane }) => void splitPane(session, pane, 'down')),
		zoomPane: () => withPane(({ session, pane }) => void zoomPane(session, pane)),
		closePane: () => withPane(({ session, pane }) => closePane(session, pane)),
		applyPreset: (id) => {
			const preset = PRESETS.find((p) => p.id === id);
			if (preset) applyTree(preset.build());
		},
		applySaved: (name) => {
			const saved = get(prefs).layouts.find((l) => l.name === name);
			if (!saved || !isLayoutNode(saved.root)) {
				toast(`Layout ${name} rusak`);
				return;
			}
			applyTree(saved.root);
		},
		stopSession: () => {
			const session = get(active);
			if (session) return confirmStopSession(session);
			toast('Tidak ada session yang aktif');
		},
		toggleMirror,
		toggleSidebar: () => setSidebarOpen(!get(sidebarOpen))
	};
}
