import { derived, get, writable } from 'svelte/store';
import * as api from './api';
import { agentsNeedingYou, agentsWorking, type AgentRow } from './agents';
import { activate, active, openTabs, views } from './stores';
import type { SessionView } from './types';

/** The agent the user last jumped to, for Ctrl+Shift+A cycling. */
export const lastJump = writable<{ session: string; paneId: string } | null>(null);
/** Last error from a sidebar navigation call, shown in the sidebar. */
export const navError = writable('');

export async function focusSpace(session: string, workspaceId: string) {
	navError.set('');
	try {
		await api.herdrCall(session, 'workspace.focus', { workspace_id: workspaceId });
	} catch (e) {
		navError.set(api.errorText(e));
	}
}

/** Session tab, then space, then pane of an agent. */
export async function jumpToAgent(row: AgentRow) {
	lastJump.set({ session: row.session, paneId: row.paneId });
	navError.set('');
	if (get(active) !== row.session) activate(row.session);
	try {
		await api.herdrCall(row.session, 'workspace.focus', { workspace_id: row.workspaceId });
		await api.herdrCall(row.session, 'pane.focus', { pane_id: row.paneId });
	} catch (e) {
		navError.set(api.errorText(e));
	}
}

/** Views of the open session tabs, in tab order. */
export const openViews = derived([openTabs, views], ([$tabs, $views]) =>
	$tabs.map((n) => $views[n]).filter((v): v is SessionView => !!v)
);
export const blockedAgents = derived(openViews, ($v) => agentsNeedingYou($v));
export const workingAgents = derived(openViews, ($v) => agentsWorking($v));
