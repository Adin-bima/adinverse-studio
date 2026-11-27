import type { Crop } from './crop';
import { relTo } from './paths';
import type { Rect } from './types';

/** A path from terminal text: `line`..`lineEnd` (1-based, inclusive) and `col` when printed. */
export type PathRef = { path: string; line?: number; lineEnd?: number; col?: number };
export type PathHit = PathRef & { start: number; end: number };

const SEG = '[\\w@.+-]+';
// Position after a path: `:12`, `:12:5`, `:12-20`, `(12,5)`, `#L12`, `#L12-L20`, ` line 12` (also `", line 12`).
const SUFFIX =
	'(?::(\\d{1,7})(?:-(\\d{1,7})|:(\\d{1,7}))?|\\((\\d{1,7}),\\s?(\\d{1,7})\\)|#L(\\d{1,7})(?:-L?(\\d{1,7}))?|(?:"?,)? line (\\d{1,7}))?';
const BARE = '[\\w@+-][\\w@.+-]*\\.[A-Za-z][A-Za-z0-9]{0,7}(?![\\w@+-])';
// `file://` URI (empty host or localhost); its path is percent-decoded afterwards.
const FILE = 'file://(?:localhost)?(/[^\\s\'"`<>()\\[\\]{}#?]+)';
const START = '(?<![\\w@.+/~:\\\\-])';

// Paths with a folder part, or a bare file name with an extension, or a `file://` URI. A match
// must not start inside a longer path-like run (so the host and path of a URL are never picked
// up); a position may follow. The Windows form also takes `\` and a drive letter. No nested
// unbounded quantifiers: one pass per start, and starts only where a run begins.
const PATH_RE = new RegExp(`${START}(?:${FILE}|((?:(?:\\.{1,2}|~)?/)?${SEG}(?:/${SEG})+|${BARE}))${SUFFIX}`, 'gi');
const WIN_RE = new RegExp(
	`${START}(?:${FILE}|((?:[A-Za-z]:[\\\\/]|(?:\\.{1,2}|~)?[\\\\/])?${SEG}(?:[\\\\/]${SEG})+|${BARE}))${SUFFIX}`,
	'gi'
);

/** Decoded local path of a `file://` URI path part; null when it does not decode cleanly. */
function filePath(raw: string): string | null {
	let path: string;
	try {
		path = decodeURIComponent(raw);
	} catch {
		return null;
	}
	if (/[\u0000-\u001f\u007f]/.test(path)) return null;
	// `file:////server/share` (UNC): another machine, never opened.
	if (/^[\\/]{2}/.test(path)) return null;
	// `file:///C:/x` is the Windows drive path `C:/x`.
	return /^\/[A-Za-z]:[\\/]/.test(path) ? path.slice(1) : path;
}

const num = (s: string | undefined) => (s === undefined ? undefined : +s);

/** File paths in one line of terminal text; columns are string indexes into `text`. */
export function findPaths(text: string, windows = false): PathHit[] {
	const out: PathHit[] = [];
	const re = windows ? WIN_RE : PATH_RE;
	re.lastIndex = 0;
	for (let m = re.exec(text); m; m = re.exec(text)) {
		let start = m.index;
		let end = m.index + m[0].length;
		let line = num(m[3] ?? m[6] ?? m[8] ?? m[10]);
		const lineEnd = num(m[4] ?? m[9]);
		let col = num(m[5] ?? m[7]);
		let path: string | null;
		if (m[1] !== undefined) {
			// URI: sentence punctuation at the end is not part of it.
			let raw = m[1];
			if (line === undefined) {
				const trimmed = raw.replace(/[.,;:]+$/, '');
				end -= raw.length - trimmed.length;
				raw = trimmed;
				// The URI part takes `:`, so `:12` / `:12:5` after it is split off here.
				const pos = /:(\d{1,7})(?::(\d{1,7}))?$/.exec(raw);
				if (pos) {
					raw = raw.slice(0, pos.index);
					line = +pos[1];
					col = num(pos[2]);
				}
			}
			path = filePath(raw);
			if (path === null) continue;
		} else {
			path = m[2];
			if (line === undefined) {
				// Trailing dots are sentence punctuation (`see src/a.ts.`).
				const trimmed = path.replace(/\.+$/, '');
				end -= path.length - trimmed.length;
				path = trimmed;
			}
			// `@src/a.ts` is how agents mention a file.
			if (path.startsWith('@')) {
				path = path.slice(1);
				start++;
			}
		}
		if (!path || /^[./\\]*$/.test(path)) continue;
		const hit: PathHit = { start, end, path };
		if (line !== undefined) {
			hit.line = line;
			if (lineEnd !== undefined && lineEnd > line) hit.lineEnd = lineEnd;
		}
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

/** Where an OSC 8 hyperlink from terminal output (untrusted) may lead. */
export type OscTarget =
	| { kind: 'file'; path: string; line?: number; lineEnd?: number }
	| { kind: 'web'; url: string }
	| { kind: 'other' };

const FILE_URI = /^file:\/\/([^/?#]*)(\/[^?#]*)(?:\?[^#]*)?(?:#(.*))?$/i;

/**
 * Sorts an OSC 8 URI: http(s) is a web link, `file://` (empty host or `localhost` only) becomes
 * a decoded local path, everything else is not supported. `#L12` / `#L12-L20` is a line range.
 */
export function oscTarget(uri: string): OscTarget {
	if (/^https?:\/\/\S+$/i.test(uri)) return { kind: 'web', url: uri };
	const m = FILE_URI.exec(uri);
	if (!m) return { kind: 'other' };
	const host = m[1].toLowerCase();
	if (host !== '' && host !== 'localhost') return { kind: 'other' };
	const path = filePath(m[2]);
	if (path === null) return { kind: 'other' };
	const out: OscTarget = { kind: 'file', path };
	const lines = /^L(\d{1,7})(?:-L?(\d{1,7}))?$/.exec(m[3] ?? '');
	if (lines) {
		out.line = +lines[1];
		if (lines[2] !== undefined && +lines[2] > out.line) out.lineEnd = +lines[2];
	}
	return out;
}

/**
 * Root-relative paths to try, in order, for a path printed in a pane at `cwd`: against the pane's
 * folder first, then the space root. A bare name (no folder part) only against the pane's
 * folder; an absolute path only when inside the root. Empty when nothing lands inside the root.
 */
export function pathCandidates(path: string, cwd: string | null, root: string): string[] {
	const out: string[] = [];
	const add = (rel: string | null) => {
		if (rel !== null && !out.includes(rel)) out.push(rel);
	};
	if (/^(?:[\\/]|[A-Za-z]:[\\/])/.test(path)) {
		add(relInRoot(path, null, root));
		return out;
	}
	if (cwd) add(relInRoot(path, cwd, root));
	if (!cwd || /[\\/]/.test(path)) add(relInRoot(path, null, root));
	return out;
}

/** What a Ctrl/Cmd+click does with what `fs_stat` found: files open and show in the tree, folders show in the tree. */
export function routeFor(kind: 'file' | 'dir' | 'other'): { viewer: boolean; reveal: boolean } {
	return { viewer: kind === 'file', reveal: kind !== 'other' };
}

type MousePress = { button: number; ctrlKey: boolean; metaKey: boolean };

/**
 * A Ctrl/Cmd mouse press or release on the terminal that the GUI keeps from xterm (so it never
 * reaches herdr or the pane program, which may hand a link to the OS opener). Not the right
 * button (the pane menu) and not Ctrl+primary on macOS (its secondary click).
 */
export function swallowsMouse(e: MousePress, mac: boolean): boolean {
	if (!e.ctrlKey && !e.metaKey) return false;
	if (e.button === 2) return false;
	return !(mac && e.button === 0 && e.ctrlKey);
}

/** The path covering screen cell `col` of a row (`cellOf` maps string index to cell), or null. */
export function hitAtCell(hits: PathHit[], cellOf: number[], col: number): PathHit | null {
	return hits.find((h) => cellOf[h.start] <= col && col <= cellOf[h.end - 1]) ?? null;
}
