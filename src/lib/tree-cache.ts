import { Lru } from './lru';
import type { FsEntry, GitMark } from './types';

/** A space switch loads its tree only after the user stayed this long (rapid switching loads nothing). */
export const TREE_DWELL_MS = 150;
/** Git marks younger than this are shown without asking git again. */
export const GIT_TTL_MS = 5_000;
/**
 * Listings of a root are trusted while its tree is shown (the watcher reports changes) and for
 * this long after it was left (no watcher then); older ones are shown at once and re-read.
 */
export const UNWATCHED_TTL_MS = 30_000;
const MAX_ROOTS = 8;
/** Total folder entries kept across all cached roots. */
export const MAX_TREE_ENTRIES = 50_000;

type Listings = { children: Record<string, FsEntry[]>; leftAt: number | null };

/** Folder listings per (root, ignored filter), for the last 8 roots. */
export class TreeCache {
	private lru: Lru<string, Listings>;
	// Roots a tree is showing (and watching) right now; only their listings stay trusted.
	private attached = new Set<string>();
	constructor(
		private now: () => number = Date.now,
		maxEntries = MAX_TREE_ENTRIES
	) {
		this.lru = new Lru({
			maxEntries: MAX_ROOTS,
			maxWeight: maxEntries,
			weigh: (_k, v) => Object.values(v.children).reduce((n, l) => n + l.length, 0)
		});
	}

	private key = (root: string, ignored: boolean) => `${ignored ? 1 : 0}${root}`;

	get(root: string, ignored: boolean): Record<string, FsEntry[]> | undefined {
		return this.lru.get(this.key(root, ignored))?.children;
	}

	/** A tree shows (and watches) this root from now on. */
	attach(root: string, ignored: boolean) {
		this.attached.add(this.key(root, ignored));
		const e = this.lru.peek(this.key(root, ignored));
		if (e && this.fresh(root, ignored)) e.leftAt = null;
	}

	/**
	 * Stores listings. Trusted until left only while the root is attached; a late reply for a
	 * root no tree shows counts as read now, unwatched (it expires like a left root).
	 */
	put(root: string, ignored: boolean, children: Record<string, FsEntry[]>) {
		const k = this.key(root, ignored);
		this.lru.set(k, { children, leftAt: this.attached.has(k) ? null : this.now() });
	}

	/** The tree stopped showing (and watching) this root. */
	leave(root: string, ignored: boolean) {
		const k = this.key(root, ignored);
		this.attached.delete(k);
		const e = this.lru.peek(k);
		if (e && e.leftAt === null) e.leftAt = this.now();
	}

	fresh(root: string, ignored: boolean): boolean {
		const e = this.lru.peek(this.key(root, ignored));
		return !!e && (e.leftAt === null || this.now() - e.leftAt < UNWATCHED_TTL_MS);
	}
}

/** `git status` marks per root, for the last 8 roots. */
export class GitCache {
	private lru = new Lru<string, { marks: Record<string, GitMark>; at: number }>({ maxEntries: MAX_ROOTS });
	constructor(private now: () => number = Date.now) {}

	peek(root: string): Record<string, GitMark> | undefined {
		return this.lru.get(root)?.marks;
	}
	set(root: string, marks: Record<string, GitMark>) {
		this.lru.set(root, { marks, at: this.now() });
	}
	fresh(root: string): boolean {
		const e = this.lru.peek(root);
		return !!e && this.now() - e.at < GIT_TTL_MS;
	}
	/** A watcher event in the root: the marks may be out of date. */
	invalidate(root: string) {
		const e = this.lru.peek(root);
		if (e) e.at = -Infinity;
	}
}

export type SwitchView = { children: Record<string, FsEntry[]> | null; marks: Record<string, GitMark> | null };

/**
 * Space switches for one tree. `switchTo` returns what is cached for the root at once; after
 * TREE_DWELL_MS without another switch it asks `fetch` for what is missing or out of date
 * (nothing, when both caches are fresh).
 */
export class RootSwitch {
	private timer: ReturnType<typeof setTimeout> | undefined;
	constructor(
		private tree: TreeCache,
		private git: GitCache
	) {}

	/** `wait`: TREE_DWELL_MS for a switch; 0 when the tree first opens (nothing to skip). */
	switchTo(root: string, ignored: boolean, fetch: (need: { tree: boolean; git: boolean }) => void, wait = TREE_DWELL_MS): SwitchView {
		this.cancel();
		const need = { tree: !this.tree.fresh(root, ignored), git: !this.git.fresh(root) };
		this.timer = setTimeout(() => {
			this.timer = undefined;
			fetch(need);
		}, wait);
		return { children: this.tree.get(root, ignored) ?? null, marks: this.git.peek(root) ?? null };
	}

	cancel() {
		clearTimeout(this.timer);
		this.timer = undefined;
	}
}

/** Shared by every file tree (one explorer at a time, but it is remounted when reopened). */
export const treeCache = new TreeCache();
export const gitCache = new GitCache();
