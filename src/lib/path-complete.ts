/** Keyboard handling for the folder autocomplete list under a path input. */

export type SuggestState = { items: string[]; index: number; open: boolean };

export type SuggestAction =
	| { type: 'move'; index: number }
	/** `drill`: keep completing inside the chosen folder (Tab). */
	| { type: 'accept'; path: string; drill: boolean }
	| { type: 'close' };

/** Next highlighted row, wrapping; -1 means none highlighted. */
export function moveIndex(len: number, index: number, delta: 1 | -1): number {
	if (len === 0) return -1;
	if (index < 0) return delta === 1 ? 0 : len - 1;
	return (index + delta + len) % len;
}

/** What a key does while the list is shown; null lets the input handle it. */
export function suggestKey(key: string, s: SuggestState): SuggestAction | null {
	if (!s.open || s.items.length === 0) return null;
	switch (key) {
		case 'ArrowDown':
			return { type: 'move', index: moveIndex(s.items.length, s.index, 1) };
		case 'ArrowUp':
			return { type: 'move', index: moveIndex(s.items.length, s.index, -1) };
		case 'Tab':
			return { type: 'accept', path: s.items[Math.max(s.index, 0)], drill: true };
		case 'Enter':
			return s.index >= 0 ? { type: 'accept', path: s.items[s.index], drill: false } : null;
		case 'Escape':
			return { type: 'close' };
		default:
			return null;
	}
}

/** `path` with exactly one trailing separator. */
export function withTrailingSep(path: string, sep: string): string {
	return /[\\/]$/.test(path) ? path : path + sep;
}

/** Splits a path into its parent (with trailing separator) and last name. */
export function splitPath(path: string): { parent: string; name: string } {
	const i = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
	return { parent: path.slice(0, i + 1), name: path.slice(i + 1) };
}
