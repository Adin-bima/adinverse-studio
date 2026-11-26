export type Action =
	| { kind: 'newSession' }
	| { kind: 'closeTab' }
	| { kind: 'gotoTab'; index: number }
	| { kind: 'nextTab' }
	| { kind: 'prevTab' }
	| { kind: 'search' }
	| { kind: 'nextWaiting' }
	| { kind: 'nextAgent' }
	| { kind: 'prevAgent' }
	| { kind: 'toggleSidebar' }
	| { kind: 'palette' }
	| { kind: 'mirrorLayout' }
	| { kind: 'toggleExplorer' }
	| { kind: 'fileSearch' };

type KeyLike = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>;

const KEY_ACTIONS = new Map<string, Action>([
	['KeyT', { kind: 'newSession' }],
	['KeyW', { kind: 'closeTab' }],
	['KeyF', { kind: 'search' }],
	['KeyA', { kind: 'nextWaiting' }],
	['BracketRight', { kind: 'nextAgent' }],
	['BracketLeft', { kind: 'prevAgent' }],
	['KeyB', { kind: 'toggleSidebar' }],
	['KeyP', { kind: 'palette' }],
	['KeyL', { kind: 'mirrorLayout' }],
	['KeyE', { kind: 'toggleExplorer' }],
	['KeyO', { kind: 'fileSearch' }],
	['PageDown', { kind: 'nextTab' }],
	['PageUp', { kind: 'prevTab' }]
]);

/**
 * GUI shortcut lookup. Matches on `code` so keyboard layout and Shift
 * (which changes `key`) do not affect the match. Returns null for anything
 * else so the terminal receives the key (e.g. Ctrl+Shift+C/V stay with xterm).
 *
 * other: Ctrl+Shift, without Alt or Meta.
 * mac:   Meta(Cmd)+Shift, without Ctrl or Alt.
 */
export function matchShortcut(e: KeyLike, platform: 'mac' | 'other'): Action | null {
	if (!e.shiftKey) return null;
	if (platform === 'other') {
		if (!e.ctrlKey || e.altKey || e.metaKey) return null;
	} else {
		if (!e.metaKey || e.ctrlKey || e.altKey) return null;
	}

	const keyAction = KEY_ACTIONS.get(e.code);
	if (keyAction) return keyAction;

	const digit = /^Digit([1-9])$/.exec(e.code);
	if (digit) return { kind: 'gotoTab', index: Number(digit[1]) - 1 };

	return null;
}
