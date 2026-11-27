/**
 * For each new block key, the index of the old block to keep in its place, or -1 for a
 * block to create. Matching prefix and suffix are kept in place; in between, a key is
 * matched to an unused old block with the same key (moved blocks), each used once.
 */
export function planPatch(old: string[], next: string[]): number[] {
	const plan = new Array<number>(next.length).fill(-1);
	let head = 0;
	while (head < old.length && head < next.length && old[head] === next[head]) {
		plan[head] = head;
		head++;
	}
	let oe = old.length;
	let ne = next.length;
	while (oe > head && ne > head && old[oe - 1] === next[ne - 1]) {
		plan[--ne] = --oe;
	}
	const pool = new Map<string, number[]>();
	for (let i = head; i < oe; i++) {
		const at = pool.get(old[i]);
		if (at) at.push(i);
		else pool.set(old[i], [i]);
	}
	for (let j = head; j < ne; j++) {
		const at = pool.get(next[j]);
		if (at?.length) plan[j] = at.shift()!;
	}
	return plan;
}
