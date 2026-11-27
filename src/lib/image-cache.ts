import { Lru } from './lru';
import type { FileContent } from './types';

export type FileMeta = { size: number; mtime: string };
export type ImageIo = {
	meta: (root: string, rels: string[]) => Promise<(FileMeta | null)[]>;
	read: (root: string, rel: string) => Promise<FileContent>;
};

/**
 * Data URLs of document images keyed by (root, rel), valid while size and mtime match.
 * Bounded by the total length of the data URLs.
 */
export class ImageCache {
	private lru: Lru<string, { size: number; mtime: string; url: string }>;

	constructor(maxBytes: number) {
		this.lru = new Lru({ maxEntries: 1000, maxWeight: maxBytes, weigh: (_k, v) => v.url.length });
	}

	get bytes() {
		return this.lru.weight;
	}

	/** Last known data URL, possibly stale: shown at once while `load` checks it. */
	peek(root: string, rel: string): string | undefined {
		return this.lru.peek(`${root}\n${rel}`)?.url;
	}

	/** Reports each file's data URL, or null when it is missing or not an image. One metadata call, reads only for misses. */
	async load(root: string, rels: string[], io: ImageIo, done: (rel: string, url: string | null) => void): Promise<void> {
		let metas: (FileMeta | null)[] | null = null;
		try {
			metas = await io.meta(root, rels);
		} catch {
			// No metadata: read everything and cache nothing.
		}
		await Promise.all(
			rels.map(async (rel, i) => {
				// undefined: no answer for this path (no metadata at all, or past the backend's
				// path cap): read it and cache nothing. null: not a file, so drop what is cached.
				const m: FileMeta | null | undefined = metas?.[i];
				const k = `${root}\n${rel}`;
				if (m === null) {
					this.lru.delete(k);
					return done(rel, null);
				}
				const hit = m && this.lru.get(k);
				if (hit && m && hit.size === m.size && hit.mtime === m.mtime) return done(rel, hit.url);
				try {
					const c = await io.read(root, rel);
					if (c.kind !== 'image') {
						this.lru.delete(k);
						return done(rel, null);
					}
					if (m) this.lru.set(k, { size: m.size, mtime: m.mtime, url: c.dataUrl });
					done(rel, c.dataUrl);
				} catch {
					done(rel, null);
				}
			})
		);
	}
}

/** Shared by all markdown views: ~50 MB of data URLs. */
export const docImages = new ImageCache(50_000_000);
