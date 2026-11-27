import { describe, expect, test, vi } from 'vitest';
import { ImageCache, type ImageIo } from './image-cache';
import type { FileContent } from './types';

const img = (url: string): FileContent => ({ kind: 'image', mime: 'image/png', dataUrl: url, size: url.length });

function io(files: Record<string, { size: number; mtime: string; url: string } | undefined>): ImageIo & { reads: string[] } {
	const reads: string[] = [];
	return {
		reads,
		meta: vi.fn(async (_root: string, rels: string[]) => rels.map((r) => (files[r] ? { size: files[r]!.size, mtime: files[r]!.mtime } : null))),
		read: vi.fn(async (_root: string, rel: string) => {
			reads.push(rel);
			const f = files[rel];
			if (!f) throw new Error('not found');
			return img(f.url);
		})
	};
}

async function collect(c: ImageCache, x: ImageIo, rels: string[]) {
	const out: Record<string, string | null> = {};
	await c.load('/r', rels, x, (rel, url) => (out[rel] = url));
	return out;
}

describe('image cache', () => {
	test('a second load of unchanged files reads nothing', async () => {
		const files = { 'a.png': { size: 3, mtime: '1.0', url: 'data:a' }, 'b.png': { size: 3, mtime: '1.0', url: 'data:b' } };
		const x = io(files);
		const c = new ImageCache(1000);
		expect(await collect(c, x, ['a.png', 'b.png'])).toEqual({ 'a.png': 'data:a', 'b.png': 'data:b' });
		expect(x.reads).toEqual(['a.png', 'b.png']);
		expect(await collect(c, x, ['a.png', 'b.png'])).toEqual({ 'a.png': 'data:a', 'b.png': 'data:b' });
		expect(x.reads).toEqual(['a.png', 'b.png']);
		expect(x.meta).toHaveBeenCalledTimes(2);
	});

	test('a changed size or mtime reads the file again', async () => {
		const files: Record<string, { size: number; mtime: string; url: string }> = { 'a.png': { size: 3, mtime: '1.0', url: 'data:a' } };
		const x = io(files);
		const c = new ImageCache(1000);
		await collect(c, x, ['a.png']);
		files['a.png'] = { size: 3, mtime: '2.0', url: 'data:a2' };
		expect(await collect(c, x, ['a.png'])).toEqual({ 'a.png': 'data:a2' });
		expect(x.reads).toEqual(['a.png', 'a.png']);
		expect(c.peek('/r', 'a.png')).toBe('data:a2');
	});

	test('missing files report null without a read', async () => {
		const x = io({});
		const c = new ImageCache(1000);
		expect(await collect(c, x, ['gone.png'])).toEqual({ 'gone.png': null });
		expect(x.reads).toEqual([]);
	});

	test('non-image content reports null and is not cached', async () => {
		const x: ImageIo = {
			meta: async (_r, rels) => rels.map(() => ({ size: 1, mtime: '1' })),
			read: async () => ({ kind: 'binary', size: 1 })
		};
		const c = new ImageCache(1000);
		expect(await collect(c, x, ['x.png'])).toEqual({ 'x.png': null });
		expect(c.peek('/r', 'x.png')).toBeUndefined();
	});

	test('without metadata the file is read and not cached', async () => {
		const x: ImageIo = { meta: async () => Promise.reject(new Error('old backend')), read: async () => img('data:z') };
		const c = new ImageCache(1000);
		expect(await collect(c, x, ['z.png'])).toEqual({ 'z.png': 'data:z' });
		expect(c.peek('/r', 'z.png')).toBeUndefined();
	});

	test('total data URL size is bounded', async () => {
		const files = { 'a.png': { size: 1, mtime: '1', url: 'x'.repeat(60) }, 'b.png': { size: 1, mtime: '1', url: 'y'.repeat(60) } };
		const c = new ImageCache(100);
		await collect(c, io(files), ['a.png', 'b.png']);
		expect(c.peek('/r', 'a.png')).toBeUndefined();
		expect(c.peek('/r', 'b.png')).toBe('y'.repeat(60));
		expect(c.bytes).toBeLessThanOrEqual(100);
	});
});

describe('image cache metadata edge cases', () => {
	test('a path with no metadata answer (past the cap) is read, not reported missing', async () => {
		const x: ImageIo = { meta: async (_r, rels) => rels.slice(0, 1).map(() => ({ size: 1, mtime: '1' })), read: async (_r, rel) => img('data:' + rel) };
		const c = new ImageCache(1000);
		expect(await collect(c, x, ['a.png', 'b.png'])).toEqual({ 'a.png': 'data:a.png', 'b.png': 'data:b.png' });
		expect(c.peek('/r', 'a.png')).toBe('data:a.png');
		expect(c.peek('/r', 'b.png')).toBeUndefined();
	});
	test('a file that is gone is dropped from the cache', async () => {
		const files: Record<string, { size: number; mtime: string; url: string } | undefined> = { 'a.png': { size: 1, mtime: '1', url: 'data:a' } };
		const c = new ImageCache(1000);
		await collect(c, io(files), ['a.png']);
		expect(c.peek('/r', 'a.png')).toBe('data:a');
		files['a.png'] = undefined;
		expect(await collect(c, io(files), ['a.png'])).toEqual({ 'a.png': null });
		expect(c.peek('/r', 'a.png')).toBeUndefined();
	});
});
