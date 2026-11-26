import { get } from 'svelte/store';
import { expect, test, vi } from 'vitest';

vi.mock('./api', () => ({ savePersisted: vi.fn(async () => null) }));
import { prefs, toggleMirror } from './stores';

test('toggleMirror flips prefs.mirrored', () => {
	const before = get(prefs).mirrored;
	toggleMirror();
	expect(get(prefs).mirrored).toBe(!before);
	toggleMirror();
	expect(get(prefs).mirrored).toBe(before);
});
