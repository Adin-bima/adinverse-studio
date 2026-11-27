import { writable } from 'svelte/store';
import * as api from './api';

/** Branch per checkout path; null = detached or unknown, absent = not asked yet. */
export const branches = writable<Record<string, string | null>>({});

const MAX_PARALLEL = 8;
const inflight = new Set<string>();
/** When each path's branch was last read or reported by the HEAD watcher. */
const readAt = new Map<string, number>();
/** Latest watch set; null until `syncWatched` first runs (direct loads accept everything). */
let watched: Set<string> | null = null;

/** Paths nobody has asked for yet (known, or being fetched, do not count). */
export function missingPaths(paths: string[], known: Record<string, string | null>): string[] {
	return [...new Set(paths)].filter((p) => !(p in known) && !inflight.has(p));
}

/** Follows `watch_heads`: forgets paths no longer watched, then reads the new ones. */
export function syncWatched(paths: string[]): Promise<void> {
	const keep = new Set(paths);
	watched = keep;
	branches.update((m) => {
		const drop = Object.keys(m).filter((p) => !keep.has(p));
		drop.forEach((p) => readAt.delete(p));
		if (drop.length === 0) return m;
		const next = { ...m };
		drop.forEach((p) => delete next[p]);
		return next;
	});
	return loadBranches(paths);
}

/** Reads the branch of each path, at most 8 requests at a time. */
export async function loadBranches(paths: string[], force = false): Promise<void> {
	let known: Record<string, string | null> = {};
	branches.subscribe((v) => (known = v))();
	const todo = force
		? [...new Set(paths)].filter((p) => !inflight.has(p))
		: missingPaths(paths, known);
	todo.forEach((p) => inflight.add(p));
	let next = 0;
	const worker = async () => {
		while (next < todo.length) {
			const path = todo[next++];
			try {
				const branch = await api.gitBranch(path);
				// The path may have left the watch set while the read was in flight.
				if (!watched || watched.has(path)) {
					readAt.set(path, Date.now());
					branches.update((m) => (m[path] === branch ? m : { ...m, [path]: branch }));
				}
			} catch {
				// Not cached, so the next watch-set change asks again.
			}
			inflight.delete(path);
		}
	};
	await Promise.all(Array.from({ length: Math.min(MAX_PARALLEL, todo.length) }, worker));
}

export function applyBranchChange(path: string, branch: string | null): void {
	readAt.set(path, Date.now());
	branches.update((m) => (m[path] === branch ? m : { ...m, [path]: branch }));
}

/** A focused space re-reads its branch only after this dwell (rapid switching reads nothing). */
export const FOCUS_DWELL_MS = 300;
/** A branch read or reported more recently than this is not read again on focus. */
export const FOCUS_FRESH_MS = 10_000;

/**
 * Re-reads the focused checkout's branch, in case a HEAD change was missed: after
 * FOCUS_DWELL_MS without another focus change, and only when the known value is older than
 * FOCUS_FRESH_MS.
 */
export function focusRefresher(): { focus: (path: string | null) => void; cancel: () => void } {
	let timer: ReturnType<typeof setTimeout> | undefined;
	const cancel = () => clearTimeout(timer);
	return {
		cancel,
		focus(path) {
			cancel();
			if (!path) return;
			timer = setTimeout(() => {
				const at = readAt.get(path);
				if (at !== undefined && Date.now() - at < FOCUS_FRESH_MS) return;
				void loadBranches([path], true);
			}, FOCUS_DWELL_MS);
		}
	};
}
