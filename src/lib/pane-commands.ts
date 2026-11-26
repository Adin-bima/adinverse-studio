import { get } from 'svelte/store';
import * as api from './api';
import { layoutApplyParams } from './layout-actions';
import { leafCount, type LayoutNode } from './layouts';
import { askConfirm } from './menu-store';
import { paneName } from './pane-actions';
import { views } from './stores';
import { toast } from './toast';
import type { Pane } from './types';

export { paneName };

/** herdr call on `session`; a failure becomes a toast and gives undefined. */
export async function paneCall(
	session: string,
	method: string,
	params: Record<string, unknown>
): Promise<unknown> {
	try {
		return await api.herdrCall(session, method, params);
	} catch (e) {
		toast(api.errorText(e));
		return undefined;
	}
}

export const splitPane = (session: string, pane: Pane, direction: 'right' | 'down') =>
	paneCall(session, 'pane.split', { target_pane_id: pane.id, direction, focus: true });

export const zoomPane = (session: string, pane: Pane) =>
	paneCall(session, 'pane.zoom', { pane_id: pane.id, mode: 'toggle' });

/**
 * Closes a pane. Its state is read again first (the agent may have started or
 * stopped while a menu was open); a working agent asks for confirmation.
 */
export async function closePane(session: string, picked: Pane): Promise<void> {
	const pane = get(views)[session]?.panes.find((p) => p.id === picked.id) ?? picked;
	if (pane.agentStatus === 'working') {
		const ok = await askConfirm({
			title: `Tutup pane ${paneName(pane)}?`,
			body: 'Agent di pane ini masih bekerja dan akan berhenti.',
			confirmLabel: 'Tutup pane',
			danger: true
		});
		if (!ok) return;
	}
	await paneCall(session, 'pane.close', { pane_id: pane.id });
}

/** Applies `tree` to the pane's tab; a layout with fewer leaves than panes is refused. */
export async function applyLayout(session: string, pane: Pane, tree: LayoutNode): Promise<void> {
	const panes = get(views)[session]?.panes ?? [pane];
	const count = panes.filter((p) => p.tabId === pane.tabId).length;
	if (leafCount(tree) < count) {
		toast(`Layout ini kurang dari jumlah pane (tab punya ${count} pane)`);
		return;
	}
	await paneCall(session, 'layout.apply', layoutApplyParams(panes, pane, tree));
}
