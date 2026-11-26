import type { Crop } from './crop';
import { relTo } from './paths';
import type { Rect } from './types';

export type PathHit = { start: number; end: number; path: string; line?: number; col?: number };

const SEG = '[\\w@.+-]+';
const SUFFIX = '(?::(\\d{1,7})(?::(\\d{1,7}))?|\\((\\d{1,7}),\\s?(\\d{1,7})\\))?';
const BARE = '[\\w@+-][\\w@.+-]*\\.[A-Za-z][A-Za-z0-9]{0,7}(?![\\w@+-])';

// Paths with a folder part, or a bare file name with an extension. A match must not start inside
// a longer path-like run (so the host and path of a URL are never picked up), and `:42`, `:42:7`
// or `(42,7)` after it is the position. The Windows form also takes `\` and a drive letter.
const PATH_RE = new RegExp(
	`(?<![\\w@.+/~:\\\\-])((?:(?:\\.{1,2}|~)?/)?${SEG}(?:/${SEG})+|${BARE})${SUFFIX}`,
	'g'
);
const WIN_RE = new RegExp(
	`(?<![\\w@.+/~:\\\\-])((?:[A-Za-z]:[\\\\/]|(?:\\.{1,2}|~)?[\\\\/])?${SEG}(?:[\\\\/]${SEG})+|${BARE})${SUFFIX}`,
	'g'
);

/** File paths in one line of terminal text; columns are string indexes into `text`. */
export function findPaths(text: string, windows = false): PathHit[] {
	const out: PathHit[] = [];
	const re = windows ? WIN_RE : PATH_RE;
	re.lastIndex = 0;
	for (let m = re.exec(text); m; m = re.exec(text)) {
		let path = m[1];
		let end = m.index + m[0].length;
		let line: number | undefined;
		let col: number | undefined;
		if (m[2] !== undefined) {
			line = +m[2];
			if (m[3] !== undefined) col = +m[3];
		} else if (m[4] !== undefined) {
			line = +m[4];
			col = +m[5];
		}
		if (line === undefined) {
			// Trailing dots are sentence punctuation (`see src/a.ts.`).
			const trimmed = path.replace(/\.+$/, '');
			end -= path.length - trimmed.length;
			path = trimmed;
		}
		if (!path || /^[./\\]*$/.test(path)) continue;
		const hit: PathHit = { start: m.index, end, path };
		if (line !== undefined) hit.line = line;
		if (col !== undefined) hit.col = col;
		out.push(hit);
	}
	return out;
}

/**
 * One screen row holds several panes side by side; this keeps only the columns of the pane
 * (`rect` is in pane-area cells, `crop.left` is the chrome before it). `offset` is the buffer
 * column the returned text starts at.
 */
export function paneSlice(lineText: string, rect: Rect, crop: Crop): { text: string; offset: number } {
	const offset = Math.max(0, rect.x + crop.left);
	return { text: lineText.slice(offset, offset + rect.width), offset };
}

type Cell = { getChars(): string; getWidth(): number };

/**
 * Text of one xterm buffer row plus the cell column of every character, so a wide glyph does
 * not shift link ranges. Reads only the cells of this row.
 */
export function rowText(getCell: (x: number) => Cell | undefined, cols: number): { text: string; cellOf: number[] } {
	let text = '';
	const cellOf: number[] = [];
	for (let x = 0; x < cols; x++) {
		const c = getCell(x);
		if (!c || c.getWidth() === 0) continue;
		const ch = c.getChars() || ' ';
		for (let i = 0; i < ch.length; i++) cellOf.push(x);
		text += ch;
	}
	return { text, cellOf };
}

function normalize(parts: string[]): string[] | null {
	const out: string[] = [];
	for (const p of parts) {
		if (p === '' || p === '.') continue;
		if (p === '..') {
			if (!out.length) return null;
			out.pop();
		} else out.push(p);
	}
	return out;
}

/** Absolute, normalized form (forward slashes) of terminal text found in a pane at `cwd`; null if it climbs above the top or needs `~`. */
export function absPath(path: string, cwd: string | null, root: string): string | null {
	if (path.startsWith('~')) return null;
	const slash = (s: string) => s.replace(/\\/g, '/');
	const p = slash(path);
	const isAbs = p.startsWith('/') || /^[A-Za-z]:\//.test(p);
	const base = isAbs ? '' : slash(cwd ?? root).replace(/\/+$/, '');
	const joined = isAbs ? p : base + '/' + p;
	const drive = /^[A-Za-z]:/.exec(joined)?.[0] ?? '';
	const n = normalize(joined.slice(drive.length).split('/'));
	return n ? drive + '/' + n.join('/') : null;
}

/**
 * Path relative to `root` for text found in a pane whose directory is `cwd`; null when it
 * lands outside `root` (or needs `~`, which the GUI cannot expand). The backend checks it again.
 */
export function relInRoot(path: string, cwd: string | null, root: string): string | null {
	const abs = absPath(path, cwd, root);
	return abs === null ? null : relTo(root, abs);
}
