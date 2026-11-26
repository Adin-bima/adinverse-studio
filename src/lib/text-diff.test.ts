import { expect, test } from 'vitest';
import { normalizeEol, textChange } from './text-diff';

const apply = (a: string, c: { from: number; to: number; insert: string }) => a.slice(0, c.from) + c.insert + a.slice(c.to);

test('equal text has no change', () => {
	expect(textChange('abc', 'abc')).toBeNull();
});

test('replaces only the differing middle', () => {
	const c = textChange('one\ntwo\nthree', 'one\n2\nthree')!;
	expect(c).toEqual({ from: 4, to: 7, insert: '2' });
});

test('result always reproduces the new text', () => {
	for (const [a, b] of [['', 'x'], ['x', ''], ['aaa', 'aa'], ['aa', 'aaa'], ['a😀b', 'a😁b']]) {
		expect(apply(a, textChange(a, b)!)).toBe(b);
	}
});

test('normalizeEol makes CRLF and CR text diff-clean against LF', () => {
	expect(normalizeEol('a\r\nb\rc\n')).toBe('a\nb\nc\n');
	expect(textChange(normalizeEol('a\r\nb'), normalizeEol('a\nb'))).toBeNull();
});
