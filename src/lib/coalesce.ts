/**
 * Wraps async work so that at most one run is in flight. Requests made while a run is
 * going collapse into a single follow-up run; each request's promise settles once a run
 * that started after it has finished. Errors are the work's own business: they are dropped.
 */
export function coalesced(work: () => Promise<void>): () => Promise<void> {
	let busy = false;
	let dirty = false;
	let waiters: (() => void)[] = [];

	async function loop() {
		busy = true;
		try {
			do {
				dirty = false;
				const done = waiters;
				waiters = [];
				try {
					await work();
				} catch {
					// reported by the work itself
				}
				for (const f of done) f();
			} while (dirty);
		} finally {
			busy = false;
		}
	}

	return () =>
		new Promise<void>((resolve) => {
			waiters.push(resolve);
			if (busy) dirty = true;
			else void loop();
		});
}

/**
 * Handler for file-change events of one file: removals go to `removed`, every other change
 * to `changed` (a coalesced reload, so a burst of events costs at most one extra load).
 */
export function fileChangeHandler(
	root: string,
	rel: string,
	on: { removed: () => void; changed: () => void }
): (e: { root: string; rel: string; kind: string }) => void {
	return (e) => {
		if (e.root !== root || e.rel !== rel) return;
		if (e.kind === 'removed') on.removed();
		else on.changed();
	};
}
