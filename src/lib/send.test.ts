import { get } from 'svelte/store';
import { expect, test, vi } from 'vitest';

vi.mock('./api', () => ({ herdrCall: vi.fn(), errorText: (e: unknown) => String(e) }));
import { loadMentionUi, mentionDraft, type MentionDraft } from './send';

const draft = { at: { x: 0, y: 0 } } as unknown as MentionDraft;

test('a failed popover chunk drops the draft', async () => {
	mentionDraft.set(draft);
	await expect(loadMentionUi(() => Promise.reject(new Error('chunk')))).rejects.toThrow('chunk');
	expect(get(mentionDraft)).toBeNull();
});

test('a loaded popover keeps the draft', async () => {
	mentionDraft.set(draft);
	expect(await loadMentionUi(async () => 'C')).toBe('C');
	expect(get(mentionDraft)).toBe(draft);
});
