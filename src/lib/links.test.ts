import { expect, test, vi } from 'vitest';
import { imageBatches, MAX_DOC_IMAGES, registerView, scrollMounted } from './links';

test('same file in two groups keeps both registered', () => {
  const a = vi.fn();
  const b = vi.fn();
  const ua = registerView('/r\nx.md', 0, a);
  const ub = registerView('/r\nx.md', 1, b);
  expect(scrollMounted('/r\nx.md', 'h', 1)).toBe(true);
  expect(b).toHaveBeenCalledWith('h');
  expect(a).not.toHaveBeenCalled();
  ub();
  expect(scrollMounted('/r\nx.md', 'h', 1)).toBe(true);
  expect(a).toHaveBeenCalledTimes(1);
  ua();
  expect(scrollMounted('/r\nx.md', 'h', 0)).toBe(false);
});

test('images: deduped by file, capped per document, external skipped', () => {
  const b = imageBatches(['a.png', null, 'a.png', 'b.png', 'c.png'], 2);
  expect([...b.load]).toEqual([['a.png', [0, 2]], ['b.png', [3]]]);
  expect(b.extra).toEqual([4]);
  const many = Array.from({ length: 30 }, (_, i) => `i${i}.png`);
  const m = imageBatches([...many, 'i0.png']);
  expect(m.load.size).toBe(MAX_DOC_IMAGES);
  expect(m.load.get('i0.png')).toEqual([0, 30]);
  expect(m.extra).toHaveLength(30 - MAX_DOC_IMAGES);
});

test('the image cap fits in one fs_meta call (backend answers at most 64 paths)', () => {
  expect(MAX_DOC_IMAGES).toBeLessThanOrEqual(64);
});
