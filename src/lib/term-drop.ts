/** Pasting file paths into a terminal: shell quoting, clipboard file lists, paste decision. */

export type PathStyle = 'posix' | 'windows';

/** Path style of the OS the shell runs on. */
export function pathStyle(platform: string): PathStyle {
	return platform.startsWith('Win') ? 'windows' : 'posix';
}

const POSIX_SAFE = /^[A-Za-z0-9_\/.,:@%+=~-]+$/;
const WINDOWS_SAFE = /^[A-Za-z0-9_\\/.:@+=~-]+$/;

// PowerShell expands these inside double quotes (and cmd expands %VAR%), so they need single quotes.
const WINDOWS_EXPANDS = /[$`%]/;

const CONTROL_CHARS = /[\x00-\x1f\x7f\x80-\x9f]/;

/** True when the path holds a control character (newline, ESC, ...); such a path is never typed. */
export function hasControlChars(path: string): boolean {
	return CONTROL_CHARS.test(path);
}

/** One path as a single shell word: bare when safe, else single quotes (POSIX) or quotes (Windows). */
export function quotePath(path: string, style: PathStyle): string {
	if (style === 'windows') {
		if (WINDOWS_SAFE.test(path)) return path;
		if (WINDOWS_EXPANDS.test(path)) return `'${path.replace(/'/g, "''")}'`;
		return `"${path}"`;
	}
	if (POSIX_SAFE.test(path)) return path;
	return `'${path.replace(/'/g, `'\\''`)}'`;
}

/** Space separated quoted paths with a trailing space, ready to type; empty for no paths. */
export function typedPaths(paths: string[], style: PathStyle): string {
	const safe = paths.filter((p) => !hasControlChars(p));
	return safe.length ? safe.map((p) => quotePath(p, style)).join(' ') + ' ' : '';
}

function uriToPath(uri: string): string | null {
	const m = /^file:\/\/([^/]*)(\/.*)$/i.exec(uri.trim());
	if (!m) return null;
	const host = m[1];
	if (host && host.toLowerCase() !== 'localhost') return null;
	let p: string;
	try {
		p = decodeURIComponent(m[2]);
	} catch {
		return null;
	}
	if (hasControlChars(p)) return null;
	// file:///C:/dir -> C:/dir
	return /^\/[A-Za-z]:[\\/]/.test(p) ? p.slice(1) : p;
}

function uriLines(text: string): string[] {
	return text.split(/\r?\n/).filter((l) => l.trim() && !l.startsWith('#'));
}

/** Absolute paths of the `file://` lines of a `text/uri-list`; comments and other schemes are ignored. */
export function parseUriList(text: string): string[] {
	return uriLines(text).flatMap((l) => uriToPath(l) ?? []);
}

/** `x-special/gnome-copied-files`: a `copy` or `cut` line, then one URI per line. */
export function parseGnomeCopied(text: string): string[] {
	const lines = text.split(/\r?\n/);
	if (!/^(copy|cut)$/.test(lines[0]?.trim() ?? '')) return [];
	return parseUriList(lines.slice(1).join('\n'));
}

/** File paths held by clipboard text in either format; empty when it is not a file list. */
export function parseClipboardFiles(text: string): string[] {
	const gnome = parseGnomeCopied(text);
	return gnome.length ? gnome : parseUriList(text);
}

/** Paths of a text made only of file URIs (optionally after a gnome `copy`/`cut` line); else empty. */
function pureFileText(text: string): string[] {
	const paths = parseClipboardFiles(text);
	if (!paths.length) return [];
	const lines = uriLines(text).filter((l) => !/^(copy|cut)$/.test(l.trim()));
	return lines.length === paths.length ? paths : [];
}

export type ClipboardSnapshot = { files: string[]; text: string | null; image: string | null };

export type PasteDecision =
	| { kind: 'paths'; paths: string[] }
	| { kind: 'text'; text: string }
	| { kind: 'none' };

/** Files win over text, text over a screenshot; the text-only case is a normal paste. */
export function decidePaste(c: ClipboardSnapshot): PasteDecision {
	if (c.files.length) return { kind: 'paths', paths: c.files };
	const fromText = c.text ? pureFileText(c.text) : [];
	if (fromText.length) return { kind: 'paths', paths: fromText };
	if (c.text) return { kind: 'text', text: c.text };
	if (c.image) return { kind: 'paths', paths: [c.image] };
	return { kind: 'none' };
}

/** The host whose viewport rect holds the point, else null. */
export function dropTarget<T extends { rect: { left: number; top: number; right: number; bottom: number } }>(
	hosts: T[],
	x: number,
	y: number
): T | null {
	return hosts.find((h) => x >= h.rect.left && x < h.rect.right && y >= h.rect.top && y < h.rect.bottom) ?? null;
}

/**
 * Smart-paste shortcut: Ctrl+Shift+V, plus Cmd+Shift+V on macOS. Plain Cmd+V stays the native
 * paste. `code` covers layouts where the V key does not produce "v".
 */
export function isPasteKey(
	e: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey' | 'altKey' | 'metaKey'> & { code?: string },
	mac: boolean
): boolean {
	if (e.altKey || !e.shiftKey) return false;
	if (e.key.toLowerCase() !== 'v' && e.code !== 'KeyV') return false;
	return mac ? e.metaKey !== e.ctrlKey : e.ctrlKey && !e.metaKey;
}

/** Pane to focus before a drop lands: the one under the cursor when it is not already focused. */
export function paneToFocus(hit: string | null, focused: string | null): string | null {
	return hit && hit !== focused ? hit : null;
}
