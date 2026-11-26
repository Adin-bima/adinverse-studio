const ID_KEY = { workspace: 'workspace_id', tab: 'tab_id', pane: 'pane_id' } as const;

/**
 * Reset context. herdr accepts `label: null` only for panes; tab and workspace
 * reject null and treat "" as an empty label, so the GUI sends the auto name:
 * tab -> String(tab number), workspace -> basename of checkout path / space cwd.
 */
export type RenameCtx = { tabNumber?: number; autoName?: string };

export function renameParams(
	kind: 'workspace' | 'tab' | 'pane',
	id: string,
	input: string,
	ctx: RenameCtx = {}
): Record<string, unknown> {
	const trimmed = input.trim();
	let label: string | null = trimmed;
	if (trimmed === '') {
		if (kind === 'pane') label = null;
		else if (kind === 'tab') label = ctx.tabNumber === undefined ? '' : String(ctx.tabNumber);
		else label = ctx.autoName ?? '';
	}
	return { [ID_KEY[kind]]: id, label };
}

export function renameKey(e: { key: string; shiftKey: boolean }): 'commit' | 'cancel' | null {
	if (e.key === 'Enter') return 'commit';
	if (e.key === 'Escape') return 'cancel';
	return null;
}
