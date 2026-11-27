/** Texts and the sequential runner for bulk space actions (spec point 29). */

export type SeqResult<T> = { done: number; failed: { item: T; error: unknown } | null };

/** Runs `fn` on each item in turn; stops at the first error. */
export async function runSequential<T>(items: T[], fn: (item: T) => Promise<unknown>): Promise<SeqResult<T>> {
	let done = 0;
	for (const item of items) {
		try {
			await fn(item);
			done++;
		} catch (error) {
			return { done, failed: { item, error } };
		}
	}
	return { done, failed: null };
}

/** Toast after a bulk run stopped at an error. */
export function stoppedText(done: number, total: number, name: string, error: string): string {
	return `${done} dari ${total} selesai. Berhenti di ${name}: ${error}`;
}

/** Body of the bulk close confirmation. */
export function closeBody(working: number): string {
	return working > 0
		? `${working} agent masih bekerja. Agent di space ini akan berhenti.`
		: 'Space berikut akan ditutup.';
}

/** Warning of the bulk worktree removal once git answered for each. */
export function dirtyWarning(dirty: string[], unreadable: string[]): string | undefined {
	const parts: string[] = [];
	if (dirty.length) {
		parts.push(`Ada perubahan yang belum di-commit di: ${dirty.join(', ')}. Perubahan itu akan hilang.`);
	}
	if (unreadable.length) parts.push(`Status git tidak bisa dibaca: ${unreadable.join(', ')}.`);
	return parts.length ? parts.join(' ') : undefined;
}

/** Right-click uses the bulk menu only for a real multi-selection that holds the item. */
export function usesBulkMenu(selected: readonly string[], id: string): boolean {
	return selected.length > 1 && selected.includes(id);
}

/** Runs `fn` over the items with at most `limit` in flight; settles every item like `Promise.allSettled`. */
export async function settleLimited<T, R>(
	items: readonly T[],
	limit: number,
	fn: (item: T) => Promise<R>
): Promise<PromiseSettledResult<R>[]> {
	const out = new Array<PromiseSettledResult<R>>(items.length);
	let next = 0;
	const worker = async () => {
		while (next < items.length) {
			const i = next++;
			try {
				out[i] = { status: 'fulfilled', value: await fn(items[i]) };
			} catch (reason) {
				out[i] = { status: 'rejected', reason };
			}
		}
	};
	await Promise.all(Array.from({ length: Math.min(Math.max(1, limit), items.length) }, worker));
	return out;
}
