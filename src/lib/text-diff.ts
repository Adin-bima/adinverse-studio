export type TextChange = { from: number; to: number; insert: string };

/** Smallest single replacement turning `a` into `b`; null when equal. Keeps the viewport stable on reload. */
export function textChange(a: string, b: string): TextChange | null {
	if (a === b) return null;
	let start = 0;
	const max = Math.min(a.length, b.length);
	while (start < max && a.charCodeAt(start) === b.charCodeAt(start)) start++;
	let endA = a.length;
	let endB = b.length;
	while (endA > start && endB > start && a.charCodeAt(endA - 1) === b.charCodeAt(endB - 1)) {
		endA--;
		endB--;
	}
	// Do not split a surrogate pair.
	if (start > 0 && start < a.length && a.charCodeAt(start - 1) >= 0xd800 && a.charCodeAt(start - 1) < 0xdc00) start--;
	return { from: start, to: endA, insert: b.slice(start, endB) };
}

/** CRLF and lone CR become LF, matching how CodeMirror stores documents. */
export const normalizeEol = (t: string) => t.replace(/\r\n?/g, '\n');
