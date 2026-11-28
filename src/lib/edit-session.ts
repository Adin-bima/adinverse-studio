import { writable } from 'svelte/store';
import type { ViewerTab } from './viewer-state';

/** Files open for editing in the viewer, by `editKey`; `dirty` while unsaved changes exist. */
export const edits = writable<Record<string, { dirty: boolean }>>({});

export type Draft = { base: string; text: string };
/** Unsaved text of an edited file whose view was unmounted (tab switch), until it mounts again. */
const drafts = new Map<string, Draft>();

export const editKey = (root: string, rel: string) => root + '\n' + rel;

export function startEdit(key: string): void {
	edits.update((e) => (e[key] ? e : { ...e, [key]: { dirty: false } }));
}

/** Leaves edit mode; any unsaved draft is dropped. */
export function endEdit(key: string): void {
	drafts.delete(key);
	edits.update((e) => {
		if (!e[key]) return e;
		const { [key]: _, ...rest } = e;
		return rest;
	});
}

export function markDirty(key: string, dirty: boolean): void {
	edits.update((e) => (!e[key] || e[key].dirty === dirty ? e : { ...e, [key]: { dirty } }));
}

export const isDirtyKey = (e: Record<string, { dirty: boolean }>, root: string, rel: string): boolean =>
	!!e[editKey(root, rel)]?.dirty;

export function stashDraft(key: string, d: Draft): void {
	drafts.set(key, d);
}

export function takeDraft(key: string): Draft | null {
	const d = drafts.get(key) ?? null;
	drafts.delete(key);
	return d;
}

type TabMode = ViewerTab['mode'];
const isMdMode = (mode: TabMode) => mode === 'render' || mode === 'source';

/** Which view draws a tab: a Markdown tab switches to the code editor while it is edited, and back after. */
export function viewFor(mode: TabMode, editing: boolean): 'markdown' | 'table' | 'code' {
	if (mode === 'table') return 'table';
	return isMdMode(mode) && !editing ? 'markdown' : 'code';
}

/** Whether a tab offers Edit: Markdown always (the editor itself refuses truncated files), code once its whole text loaded. */
export function canEdit(mode: TabMode, editable: boolean): boolean {
	return isMdMode(mode) || (mode === 'code' && editable);
}
