import { get } from 'svelte/store';
import { beforeEach, describe, expect, it } from 'vitest';
import { canEdit, editKey, edits, endEdit, isDirtyKey, markDirty, startEdit, stashDraft, takeDraft, viewFor } from './edit-session';

describe('edit session', () => {
	beforeEach(() => edits.set({}));

	it('tracks editing and dirty per file', () => {
		const k = editKey('/r', 'a.ts');
		expect(get(edits)[k]).toBeUndefined();
		startEdit(k);
		expect(get(edits)[k]).toEqual({ dirty: false });
		markDirty(k, true);
		expect(isDirtyKey(get(edits), '/r', 'a.ts')).toBe(true);
		expect(isDirtyKey(get(edits), '/r', 'b.ts')).toBe(false);
		endEdit(k);
		expect(get(edits)[k]).toBeUndefined();
	});

	it('marking dirty does nothing for a file not being edited', () => {
		markDirty(editKey('/r', 'a.ts'), true);
		expect(get(edits)).toEqual({});
	});

	it('keeps an unsaved draft across a remount, once', () => {
		const k = editKey('/r', 'a.ts');
		startEdit(k);
		stashDraft(k, { base: 'old', text: 'new' });
		expect(takeDraft(k)).toEqual({ base: 'old', text: 'new' });
		expect(takeDraft(k)).toBeNull();
	});

	it('ending an edit drops its draft', () => {
		const k = editKey('/r', 'a.ts');
		startEdit(k);
		stashDraft(k, { base: 'old', text: 'new' });
		endEdit(k);
		expect(takeDraft(k)).toBeNull();
	});
});

describe('markdown editing', () => {
	it('draws a Markdown tab in the editor only while it is edited', () => {
		expect(viewFor('render', false)).toBe('markdown');
		expect(viewFor('source', false)).toBe('markdown');
		expect(viewFor('render', true)).toBe('code');
		expect(viewFor('source', true)).toBe('code');
		expect(viewFor('code', true)).toBe('code');
		expect(viewFor('table', false)).toBe('table');
	});

	it('offers Edit for Markdown tabs and for whole text files', () => {
		expect(canEdit('render', false)).toBe(true);
		expect(canEdit('source', false)).toBe(true);
		expect(canEdit('code', true)).toBe(true);
		expect(canEdit('code', false)).toBe(false);
		expect(canEdit('table', true)).toBe(false);
		expect(canEdit('image', true)).toBe(false);
	});
});
