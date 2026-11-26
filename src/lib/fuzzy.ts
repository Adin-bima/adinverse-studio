/** Characters after which a letter counts as the start of a word. */
const BOUNDARY = new Set([' ', '-', '/', '\\', '_', '.', '›', ':']);
const BASE = 1;
const WORD_START = 8;
const CAMEL = 4;
const CONSECUTIVE = 5;
/** Marks "no match ending here" in the score rows. */
const NONE = -1;

// Two score rows reused across calls; grown on demand.
let rowA = new Int32Array(64);
let rowB = new Int32Array(64);

/**
 * Best subsequence score of `q` in `text`. `q` and `lower` must already be
 * lower case; `text` is the original (for camelCase humps). Each matched
 * character scores `BASE`, plus `WORD_START` at the start of a word (string
 * start or after a `BOUNDARY` character) or `CAMEL` on a camelCase hump, plus
 * `CONSECUTIVE` when it directly follows the previous match. The best
 * alignment wins, not the first one found. Null when `q` is not a subsequence.
 */
export function scoreLower(q: string, text: string, lower: string): number | null {
	if (!q) return 0;
	const n = lower.length;
	if (q.length > n) return null;
	// Cheap reject before the full alignment: most candidates do not match.
	for (let i = 0, from = 0; i < q.length; i++) {
		const at = lower.indexOf(q[i], from);
		if (at < 0) return null;
		from = at + 1;
	}
	if (rowA.length < n) {
		rowA = new Int32Array(n * 2);
		rowB = new Int32Array(n * 2);
	}
	let prev = rowA;
	let cur = rowB;
	const own = (j: number) => {
		if (j === 0 || BOUNDARY.has(text[j - 1])) return BASE + WORD_START;
		if (text[j] !== lower[j] && text[j - 1] === lower[j - 1]) return BASE + CAMEL;
		return BASE;
	};
	for (let i = 0; i < q.length; i++) {
		const c = q[i];
		// Best prev[j'] for j' < j - 1: a match after a gap.
		let gapBest = NONE;
		for (let j = 0; j < n; j++) {
			if (i > 0 && j >= 2 && prev[j - 2] > gapBest) gapBest = prev[j - 2];
			if (lower[j] !== c) {
				cur[j] = NONE;
				continue;
			}
			if (i === 0) {
				cur[j] = own(j);
				continue;
			}
			let best = gapBest;
			if (j >= 1 && prev[j - 1] !== NONE && prev[j - 1] + CONSECUTIVE > best) best = prev[j - 1] + CONSECUTIVE;
			cur[j] = best === NONE ? NONE : best + own(j);
		}
		const t = prev;
		prev = cur;
		cur = t;
	}
	let max = NONE;
	for (let j = 0; j < n; j++) if (prev[j] > max) max = prev[j];
	return max === NONE ? null : max;
}

/**
 * Case-insensitive subsequence match; whitespace in `query` is ignored. Higher
 * is better, null when the query does not match. Shared by the command palette
 * and the file search.
 */
export function fuzzyScore(query: string, text: string): number | null {
	return scoreLower(query.toLowerCase().replace(/\s+/g, ''), text, text.toLowerCase());
}
