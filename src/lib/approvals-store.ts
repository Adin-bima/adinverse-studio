import { writable } from 'svelte/store';
import * as api from './api';

/** Pending approvals of every team; filled by `initApprovals`. */
export const approvals = writable<api.ApprovalEntry[]>([]);

export async function initApprovals(): Promise<() => void> {
	// Listen first so a change between the read and the listener is not lost.
	const unlisten = await api.onApprovals((v) => approvals.set(Array.isArray(v?.approvals) ? v.approvals : []));
	try {
		approvals.set(await api.approvalsList());
	} catch {
		/* the event fills it later */
	}
	return unlisten;
}
