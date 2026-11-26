import { get } from 'svelte/store';
import * as api from './api';
import { upsertLayout } from './layout-actions';
import { exportedRoot, stripPaneIds } from './layouts';
import { prefs, updatePrefs } from './stores';
import { toast } from './toast';

/** Exports the tab's layout without pane ids and saves it under `name`. */
export async function saveTabLayout(session: string, tabId: string, name: string): Promise<void> {
	try {
		const result = await api.herdrCall(session, 'layout.export', { tab_id: tabId });
		const root = exportedRoot(result);
		if (!root) throw new Error('herdr tidak mengirim layout');
		updatePrefs({ layouts: upsertLayout(get(prefs).layouts, { name, root: stripPaneIds(root) }) });
		toast(`Layout ${name} disimpan`);
	} catch (e) {
		toast(api.errorText(e));
	}
}
