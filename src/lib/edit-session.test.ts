import { get } from 'svelte/store';
import { beforeEach, describe, expect, it } from 'vitest';
import { editKey, edits, endEdit, isDirtyKey, markDirty, startEdit, stashDraft, takeDraft } from './edit-session';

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
