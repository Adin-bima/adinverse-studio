import { derived, get, writable } from 'svelte/store';
import * as api from './api';
import { agentsNeedingYou, agentsNeedingYouIn, agentsWorking, agentsWorkingIn, type AgentRow } from './agents';
import { queuePanelOpen } from './queue';
import { activate, active, openTabs, views } from './stores';
import { markPendingClick, setLastActiveFromClick, spacePane, type PaneRef } from './last-pane';
import type { SessionView } from './types';

/** The agent the user last jumped to, for Ctrl+Shift+A cycling. */
export const lastJump = writable<{ session: string; paneId: string; at?: number } | null>(null);
/** Last error from a sidebar navigation call, shown in the sidebar. */
export const navError = writable('');

export async function focusSpace(session: string, workspaceId: string) {
	// A favorite, sidebar or palette click on a space: its pane becomes the last active one.
	markPendingClick(session, spacePane(get(views)[session] ?? null, workspaceId));
	queuePanelOpen.set(false);
	navError.set('');
	try {
		await api.herdrCall(session, 'workspace.focus', { workspace_id: workspaceId });
	} catch (e) {
		navError.set(api.errorText(e));
	}
}

/** Session tab, then space, then pane of an agent. */
export async function jumpToAgent(row: Pick<AgentRow, 'session' | 'workspaceId' | 'paneId'>) {
	lastJump.set({ session: row.session, paneId: row.paneId, at: Date.now() });
	setLastActiveFromClick({ session: row.session, paneId: row.paneId });
	queuePanelOpen.set(false);
	navError.set('');
	if (get(active) !== row.session) activate(row.session);
	try {
		await api.herdrCall(row.session, 'workspace.focus', { workspace_id: row.workspaceId });
		await api.herdrCall(row.session, 'pane.focus', { pane_id: row.paneId });
	} catch (e) {
		navError.set(api.errorText(e));
	}
}

/** Asks the terminal of `session` to take keyboard focus (it may already be the visible one). */
export const FOCUS_TERMINAL = 'studio:focus-terminal';

/** Session tab, space and pane of `ref`, then keyboard focus in its terminal. */
export async function openPane(ref: PaneRef): Promise<void> {
	setLastActiveFromClick(ref);
	queuePanelOpen.set(false);
	navError.set('');
	if (get(active) !== ref.session) activate(ref.session);
	const pane = get(views)[ref.session]?.panes.find((p) => p.id === ref.paneId);
	try {
		if (pane) await api.herdrCall(ref.session, 'workspace.focus', { workspace_id: pane.workspaceId });
		await api.herdrCall(ref.session, 'pane.focus', { pane_id: ref.paneId });
	} catch (e) {
		navError.set(api.errorText(e));
	}
	window.dispatchEvent(new CustomEvent(FOCUS_TERMINAL, { detail: ref.session }));
}

/** Views of the open session tabs, in tab order. */
export const openViews = derived([openTabs, views], ([$tabs, $views]) =>
	$tabs.map((n) => $views[n]).filter((v): v is SessionView => !!v)
);
export const blockedAgents = derived(openViews, ($v) => agentsNeedingYou($v));
export const workingAgents = derived(openViews, ($v) => agentsWorking($v));
/** "Agent butuh kamu" in the sidebar and its collapsed rail: only the active session tab. */
export const activeBlockedAgents = derived([openViews, active], ([$v, $a]) => agentsNeedingYouIn($v, $a));
/** "Sedang jalan" in the sidebar: only the active session tab. */
export const activeWorkingAgents = derived([openViews, active], ([$v, $a]) => agentsWorkingIn($v, $a));
