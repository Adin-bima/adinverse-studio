import { writable } from 'svelte/store';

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
