import { describe, expect, it } from 'vitest';
import { effectiveMode, storedMode, withMode } from './studio-mode';

describe('studio-mode', () => {
	it('effective_mode_needs_feature', () => {
		expect(storedMode({ kerja: 'studio' }, 'kerja')).toBe('studio');
		expect(storedMode({ kerja: 'studio' }, 'lain')).toBe('default');
		expect(storedMode({ kerja: 'studio' }, null)).toBe('default');
		expect(storedMode(undefined, 'kerja')).toBe('default');
		expect(effectiveMode('studio', false)).toBe('default');
		expect(effectiveMode('studio', true)).toBe('studio');
		expect(effectiveMode('default', true)).toBe('default');
		const input: Record<string, 'studio'> = { kerja: 'studio' };
		expect(withMode(input, 'kerja', 'default')).toEqual({});
		expect(input).toEqual({ kerja: 'studio' });
		const out = withMode(input, 'dua', 'studio');
		expect(out).toEqual({ kerja: 'studio', dua: 'studio' });
		expect(out).not.toBe(input);
	});
});
