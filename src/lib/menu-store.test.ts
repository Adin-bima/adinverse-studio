import { get } from 'svelte/store';
import { expect, test } from 'vitest';
import { askConfirm, askConfirmLive, confirmBlocked, confirmRequest } from './menu-store';

const req = { title: 'T', body: 'B', confirmLabel: 'OK', status: 'Memeriksa perubahan…' };

test('askConfirmLive opens at once and fills in text later', async () => {
	const ask = askConfirmLive(req);
	expect(get(confirmRequest)?.status).toBe('Memeriksa perubahan…');
	ask.update({ status: undefined, warning: 'dirty' });
	expect(get(confirmRequest)).toMatchObject({ title: 'T', warning: 'dirty', status: undefined });
	get(confirmRequest)?.resolve({ checked: true });
	expect(await ask.answer).toEqual({ checked: true });
});

test('an update after the dialog was replaced leaves the new one alone', async () => {
	const first = askConfirmLive(req);
	const second = askConfirm({ title: 'Other', body: 'B', confirmLabel: 'OK' });
	expect(await first.answer).toBeNull();
	first.update({ warning: 'late' });
	expect(get(confirmRequest)?.title).toBe('Other');
	expect(get(confirmRequest)?.warning).toBeUndefined();
	get(confirmRequest)?.resolve(null);
	expect(await second).toBeNull();
});

test('confirm stays blocked while the status line shows a running check', () => {
	expect(confirmBlocked({ status: 'Memeriksa perubahan…' })).toBe(true);
	expect(confirmBlocked({ status: undefined })).toBe(false);
	expect(confirmBlocked({})).toBe(false);
});
