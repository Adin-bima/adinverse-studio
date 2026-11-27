import type { FsEntry, GitMark } from './types';

/** Folder reloads after watcher events: trailing delay and the most a steady stream waits. */
export const DIR_RELOAD_MS = 250;
export const DIR_RELOAD_MAX_MS = 1_000;
/** Git marks after watcher events (index.lock churn while an agent commits). */
export const GIT_REFRESH_MS = 500;
export const GIT_REFRESH_MAX_MS = 2_000;
/** A new temp-looking entry is shown only once it has existed this long. */
export const TEMP_SETTLE_MS = 400;

/** Same rows: names, kinds and flags in order (sizes and times are not shown, so not compared). */
export function sameListing(a: FsEntry[] | undefined, b: FsEntry[]): boolean {
	if (!a || a.length !== b.length) return false;
	for (let i = 0; i < a.length; i++) {
		const x = a[i];
		const y = b[i];
		if (x.name !== y.name || x.rel !== y.rel || x.isDir !== y.isDir || x.ignored !== y.ignored || x.hidden !== y.hidden) return false;
	}
	return true;
}

export function sameMarks(a: Record<string, GitMark>, b: Record<string, GitMark>): boolean {
	const ka = Object.keys(a);
	if (ka.length !== Object.keys(b).length) return false;
	return ka.every((k) => a[k] === b[k]);
}

/**
 * Names editors and agents use for atomic writes and swap files: `x.tmp`, `x.tmp.123.456`,
 * `.x.swp`, `x~`, `.#x`, `#x#`, `x.part`, `.goutputstream-*`, vim's `4913`.
 */
const TEMP = /(\.tmp(\.[\w-]+)*|\.sw[a-p]|~|\.part|\.crdownload)$|^\.#|^#.*#$|^\.goutputstream-|^4913$/i;
export const isTempName = (name: string) => TEMP.test(name);

/**
 * Hides new temp-looking files until they have existed for TEMP_SETTLE_MS, so files written
 * with a temp name and renamed right away never flash a row. Removals show at once.
 */
export class TempFilter {
	// First time each temp-looking entry was listed, per folder.
	private seen = new Map<string, Map<string, number>>();
	constructor(private now: () => number = Date.now) {}

	/**
	 * Entries of folder `dir` to show. `held` > 0: some are hidden; read the folder again after
	 * that many ms to show the ones that stayed. `hold` false (a folder read on open, expand or
	 * reload, not after a watcher event): every entry counts as old and shows at once.
	 */
	apply(dir: string, list: FsEntry[], hold = true): { list: FsEntry[]; held: number } {
		const t = this.now();
		const before = this.seen.get(dir);
		const now = new Map<string, number>();
		let held = 0;
		const out = list.filter((e) => {
			if (e.isDir || !isTempName(e.name)) return true;
			const first = before?.get(e.rel) ?? (hold ? t : -Infinity);
			now.set(e.rel, first);
			const age = t - first;
			if (age >= TEMP_SETTLE_MS) return true;
			held = Math.max(held, TEMP_SETTLE_MS - age);
			return false;
		});
		// Gone entries are forgotten: a later file with the same name starts over.
		if (now.size) this.seen.set(dir, now);
		else this.seen.delete(dir);
		return { list: out, held };
	}

	clear() {
		this.seen.clear();
	}
}

/**
 * Trailing calls per key: runs `fn(key)` once `wait` ms passed without another request, but no
 * later than `maxWait` ms after the first request of a burst.
 */
export class Trailing {
	private timers = new Map<string, { t: ReturnType<typeof setTimeout>; first: number }>();
	constructor(
		private wait: number,
		private maxWait: number,
		private fn: (key: string) => void,
		private now: () => number = Date.now
	) {}

	request(key: string) {
		const cur = this.timers.get(key);
		const first = cur?.first ?? this.now();
		if (cur) clearTimeout(cur.t);
		const delay = Math.max(0, Math.min(this.wait, first + this.maxWait - this.now()));
		const t = setTimeout(() => {
			this.timers.delete(key);
			this.fn(key);
		}, delay);
		this.timers.set(key, { t, first });
	}

	cancel() {
		for (const { t } of this.timers.values()) clearTimeout(t);
		this.timers.clear();
	}
}

/**
 * Folder refreshes driven by watcher events: coalesced per folder, temp files held back, and
 * the listing committed only when the rows really changed.
 */
export class DirRefresher {
	private trailing: Trailing;
	private temps: TempFilter;
	constructor(
		private io: {
			read: (rel: string) => Promise<FsEntry[]>;
			current: (rel: string) => FsEntry[] | undefined;
			commit: (rel: string, list: FsEntry[]) => void;
			failed: (rel: string, e: unknown) => void;
		},
		now: () => number = Date.now
	) {
		this.temps = new TempFilter(now);
		this.trailing = new Trailing(DIR_RELOAD_MS, DIR_RELOAD_MAX_MS, (rel) => void this.read(rel, true), now);
	}

	/** A watcher event for folder `rel`. */
	changed(rel: string) {
		this.trailing.request(rel);
	}

	/** Reads `rel` now (open, expand, reload): temp files already there show at once. */
	load(rel: string): Promise<void> {
		return this.read(rel, false);
	}

	private holds = new Set<ReturnType<typeof setTimeout>>();

	private async read(rel: string, hold: boolean): Promise<void> {
		let raw: FsEntry[];
		try {
			raw = await this.io.read(rel);
		} catch (e) {
			this.io.failed(rel, e);
			return;
		}
		const { list, held } = this.temps.apply(rel, raw, hold);
		if (held > 0) {
			const t = setTimeout(() => {
				this.holds.delete(t);
				this.trailing.request(rel);
			}, held);
			this.holds.add(t);
		}
		if (!sameListing(this.io.current(rel), list)) this.io.commit(rel, list);
	}

	cancel() {
		this.trailing.cancel();
		for (const t of this.holds) clearTimeout(t);
		this.holds.clear();
		this.temps.clear();
	}
}

/** Folders to read again when `rel` is expanded: itself and its expanded descendants (unwatched while collapsed). */
export function expandTargets(rel: string, expanded: Iterable<string>): string[] {
	return [rel, ...[...expanded].filter((d) => d.startsWith(rel + '/'))];
}
