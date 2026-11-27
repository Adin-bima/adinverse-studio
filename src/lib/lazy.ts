/**
 * Components not needed for the first paint, each loaded once on first use.
 * A failed load (chunk fetch error) is tried again on the next call.
 */
export function lazyComponent<T>(load: () => Promise<{ default: T }>): () => Promise<T> {
	let pending: Promise<T> | null = null;
	return () =>
		(pending ??= load().then(
			(m) => m.default,
			(e) => {
				pending = null;
				throw e;
			}
		));
}

export const loadSaveLayoutDialog = lazyComponent(() => import('../components/SaveLayoutDialog.svelte'));
export const loadCommandPalette = lazyComponent(() => import('../components/CommandPalette.svelte'));
export const loadExplorerPanel = lazyComponent(() => import('../components/ExplorerPanel.svelte'));
/** CodeMirror, markdown and mermaid come in with the viewer. */
export const loadViewerArea = lazyComponent(() => import('../components/ViewerArea.svelte'));
export const loadFileSearch = lazyComponent(() => import('../components/FileSearch.svelte'));
export const loadMentionPopover = lazyComponent(() => import('../components/MentionPopover.svelte'));
export const loadNotificationCenter = lazyComponent(() => import('../components/NotificationCenter.svelte'));
export const loadSettingsDialog = lazyComponent(() => import('../components/SettingsDialog.svelte'));
export const loadMcpInstallDialog = lazyComponent(() => import('../components/McpInstallDialog.svelte'));
export const loadTableView = lazyComponent(() => import('../components/TableView.svelte'));
