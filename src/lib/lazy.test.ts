import { expect, test, vi } from 'vitest';
import { lazyComponent } from './lazy';

test('loads once and shares the result', async () => {
	const load = vi.fn(async () => ({ default: 'C' }));
	const get = lazyComponent(load);
	expect(await Promise.all([get(), get()])).toEqual(['C', 'C']);
	expect(await get()).toBe('C');
	expect(load).toHaveBeenCalledTimes(1);
});

test('a failed load is retried on the next call', async () => {
	const load = vi
		.fn<() => Promise<{ default: string }>>()
		.mockRejectedValueOnce(new Error('chunk'))
		.mockResolvedValueOnce({ default: 'C' });
	const get = lazyComponent(load);
	await expect(get()).rejects.toThrow('chunk');
	expect(await get()).toBe('C');
	expect(load).toHaveBeenCalledTimes(2);
});
