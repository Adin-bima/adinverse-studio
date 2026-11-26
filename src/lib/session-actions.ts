import * as api from './api';
import { askConfirm } from './menu-store';
import { refreshSessions } from './stores';
import { toast } from './toast';

/** Asks first, then stops the session and refreshes the list. */
export async function confirmStopSession(name: string): Promise<void> {
	const ok = await askConfirm({
		title: `Stop session ${name}?`,
		body: 'Semua agent di session ini akan berhenti.',
		confirmLabel: 'Stop session',
		danger: true
	});
	if (!ok) return;
	try {
		await api.stopSession(name);
		await refreshSessions();
	} catch (e) {
		toast(api.errorText(e));
	}
}
