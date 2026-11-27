import { describe, expect, test } from 'vitest';
import { matchShortcut, matchZoom, matchZoomWheel } from './shortcuts';

type Ev = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>;

// Ctrl+Shift baseline; tests override modifiers per case.
const k = (key: string, code: string): Ev => ({
	key,
	code,
	ctrlKey: true,
	shiftKey: true,
	altKey: false,
	metaKey: false
});

describe('matchShortcut', () => {
	test('ctrl+shift only', () => {
		expect(matchShortcut(k('T', 'KeyT'), 'other')).toEqual({ kind: 'newSession' });
		expect(matchShortcut({ ...k('T', 'KeyT'), ctrlKey: false, metaKey: true }, 'mac')).toEqual({
			kind: 'newSession'
		});
		expect(matchShortcut(k('T', 'KeyT'), 'mac')).toBeNull();
		expect(matchShortcut(k('!', 'Digit1'), 'other')).toEqual({ kind: 'gotoTab', index: 0 });
		expect(matchShortcut(k('C', 'KeyC'), 'other')).toBeNull();
		expect(matchShortcut({ ...k('T', 'KeyT'), altKey: true }, 'other')).toBeNull();
		expect(
			matchShortcut(
				{ key: 't', code: 'KeyT', ctrlKey: true, shiftKey: false, altKey: false, metaKey: false },
				'other'
			)
		).toBeNull();
	});

	test('ctrl+shift+C and ctrl+shift+V stay with the terminal', () => {
		expect(matchShortcut(k('C', 'KeyC'), 'other')).toBeNull();
		expect(matchShortcut(k('V', 'KeyV'), 'other')).toBeNull();
	});

	test('other: rejects meta and alt', () => {
		expect(matchShortcut({ ...k('T', 'KeyT'), metaKey: true }, 'other')).toBeNull();
		expect(matchShortcut({ ...k('T', 'KeyT'), altKey: true }, 'other')).toBeNull();
	});

	test('other: matches every action key', () => {
		expect(matchShortcut(k('W', 'KeyW'), 'other')).toEqual({ kind: 'closeTab' });
		expect(matchShortcut(k('F', 'KeyF'), 'other')).toEqual({ kind: 'search' });
		expect(matchShortcut(k('A', 'KeyA'), 'other')).toEqual({ kind: 'nextWaiting' });
		expect(matchShortcut(k('B', 'KeyB'), 'other')).toEqual({ kind: 'toggleSidebar' });
		expect(matchShortcut(k('L', 'KeyL'), 'other')).toEqual({ kind: 'mirrorLayout' });
		expect(matchShortcut(k('PageDown', 'PageDown'), 'other')).toEqual({ kind: 'nextTab' });
		expect(matchShortcut(k('PageUp', 'PageUp'), 'other')).toEqual({ kind: 'prevTab' });
		expect(matchShortcut(k('!', 'Digit9'), 'other')).toEqual({ kind: 'gotoTab', index: 8 });
	});

	test('ctrl+shift+p opens the palette', () => {
		expect(matchShortcut(k('P', 'KeyP'), 'other')).toEqual({ kind: 'palette' });
	});

	test('matches on e.code, not e.key', () => {
		expect(matchShortcut(k('Τ', 'KeyT'), 'other')).toEqual({ kind: 'newSession' });
		expect(matchShortcut(k('t', 'KeyX'), 'other')).toBeNull();
	});

	test('mac: Meta+Shift matches, Ctrl or Alt rejects', () => {
		const meta = { ...k('T', 'KeyT'), ctrlKey: false, metaKey: true };
		expect(matchShortcut(meta, 'mac')).toEqual({ kind: 'newSession' });
		expect(matchShortcut({ ...meta, ctrlKey: true }, 'mac')).toBeNull();
		expect(matchShortcut({ ...meta, altKey: true }, 'mac')).toBeNull();
		expect(matchShortcut(k('T', 'KeyT'), 'mac')).toBeNull();
	});

	test('mac: action keys', () => {
		const meta = (key: string, code: string): Ev => ({ ...k(key, code), ctrlKey: false, metaKey: true });
		expect(matchShortcut(meta('W', 'KeyW'), 'mac')).toEqual({ kind: 'closeTab' });
		expect(matchShortcut(meta('F', 'KeyF'), 'mac')).toEqual({ kind: 'search' });
		expect(matchShortcut(meta('A', 'KeyA'), 'mac')).toEqual({ kind: 'nextWaiting' });
		expect(matchShortcut(meta('B', 'KeyB'), 'mac')).toEqual({ kind: 'toggleSidebar' });
		expect(matchShortcut(meta('L', 'KeyL'), 'mac')).toEqual({ kind: 'mirrorLayout' });
		expect(matchShortcut(meta('PageDown', 'PageDown'), 'mac')).toEqual({ kind: 'nextTab' });
		expect(matchShortcut(meta('PageUp', 'PageUp'), 'mac')).toEqual({ kind: 'prevTab' });
		expect(matchShortcut(meta('!', 'Digit1'), 'mac')).toEqual({ kind: 'gotoTab', index: 0 });
		expect(matchShortcut(meta('C', 'KeyC'), 'mac')).toBeNull();
	});

	test('ctrl+shift+] and [', () => {
		expect(matchShortcut(k('}', 'BracketRight'), 'other')).toEqual({ kind: 'nextAgent' });
		expect(matchShortcut(k('{', 'BracketLeft'), 'other')).toEqual({ kind: 'prevAgent' });
	});

	test('explorer and file search shortcuts', () => {
		expect(matchShortcut(k('E', 'KeyE'), 'other')).toEqual({ kind: 'toggleExplorer' });
		expect(matchShortcut({ ...k('O', 'KeyO'), ctrlKey: false, metaKey: true }, 'mac')).toEqual({
			kind: 'fileSearch'
		});
	});
});

describe('toggleTerminal', () => {
	test('Ctrl+Shift+M toggles the terminal', () => {
		expect(matchShortcut({ key: 'M', code: 'KeyM', ctrlKey: true, shiftKey: true, altKey: false, metaKey: false }, 'other')).toEqual({ kind: 'toggleTerminal' });
		expect(matchShortcut({ key: 'M', code: 'KeyM', ctrlKey: false, shiftKey: true, altKey: false, metaKey: true }, 'mac')).toEqual({ kind: 'toggleTerminal' });
	});
});

describe('zoom shortcuts', () => {
	const k = (code: string, o: Partial<Record<'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey', boolean>> = {}) => ({
		key: '',
		code,
		ctrlKey: false,
		shiftKey: false,
		altKey: false,
		metaKey: false,
		...o
	});
	test('maps = + - 0 with Ctrl (other) or Cmd (mac)', () => {
		expect(matchZoom(k('Equal', { ctrlKey: true }), 'other')).toBe('in');
		expect(matchZoom(k('Equal', { ctrlKey: true, shiftKey: true }), 'other')).toBe('in');
		expect(matchZoom(k('NumpadAdd', { ctrlKey: true }), 'other')).toBe('in');
		expect(matchZoom(k('Minus', { ctrlKey: true }), 'other')).toBe('out');
		expect(matchZoom(k('Digit0', { ctrlKey: true }), 'other')).toBe('reset');
		expect(matchZoom(k('Equal', { metaKey: true }), 'mac')).toBe('in');
		expect(matchZoom(k('Equal', { ctrlKey: true }), 'mac')).toBeNull();
		expect(matchZoom(k('Equal', { metaKey: true }), 'other')).toBeNull();
	});
	test('leaves Alt, plain keys and Shift+Minus/0 to the terminal', () => {
		expect(matchZoom(k('Equal'), 'other')).toBeNull();
		expect(matchZoom(k('Equal', { ctrlKey: true, altKey: true }), 'other')).toBeNull();
		expect(matchZoom(k('Minus', { ctrlKey: true, shiftKey: true }), 'other')).toBeNull();
		expect(matchZoom(k('Digit0', { ctrlKey: true, shiftKey: true }), 'other')).toBeNull();
		expect(matchShortcut(k('Digit0', { ctrlKey: true, shiftKey: true }), 'other')).toBeNull();
	});
	test('wheel zooms only with the modifier', () => {
		expect(matchZoomWheel({ deltaY: -3, ctrlKey: true, metaKey: false, altKey: false }, 'other')).toBe('in');
		expect(matchZoomWheel({ deltaY: 3, ctrlKey: true, metaKey: false, altKey: false }, 'other')).toBe('out');
		expect(matchZoomWheel({ deltaY: 3, ctrlKey: false, metaKey: false, altKey: false }, 'other')).toBeNull();
		expect(matchZoomWheel({ deltaY: 3, ctrlKey: false, metaKey: true, altKey: false }, 'mac')).toBe('out');
		expect(matchZoomWheel({ deltaY: 0, ctrlKey: true, metaKey: false, altKey: false }, 'other')).toBeNull();
	});
});

test('zoom falls back to e.key on other layouts', () => {
	const k = (key: string, shiftKey = false) => ({ key, code: 'KeyX', ctrlKey: true, shiftKey, altKey: false, metaKey: false });
	expect(matchZoom(k('+', true), 'other')).toBe('in');
	expect(matchZoom(k('-'), 'other')).toBe('out');
	expect(matchZoom(k('0'), 'other')).toBe('reset');
});
