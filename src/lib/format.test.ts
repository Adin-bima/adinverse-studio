import { expect, test } from 'vitest';
import { formatSize } from './format';

test('formats sizes with a decimal comma', () => {
  expect(formatSize(0)).toBe('0 B');
  expect(formatSize(512)).toBe('512 B');
  expect(formatSize(1536)).toBe('1,5 KB');
  expect(formatSize(1.2 * 1024 * 1024)).toBe('1,2 MB');
  expect(formatSize(3 * 1024 ** 3)).toBe('3,0 GB');
});
