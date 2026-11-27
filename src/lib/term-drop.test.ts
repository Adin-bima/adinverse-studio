import { describe, expect, it } from 'vitest';
import {
	decidePaste,
	dropTarget,
	hasControlChars,
	isPasteKey,
	parseClipboardFiles,
	parseGnomeCopied,
	parseUriList,
	paneToFocus,
	pathStyle,
	quotePath,
	typedPaths
} from './term-drop';

describe('quotePath', () => {
	it('leaves safe POSIX paths bare', () => {
		expect(quotePath('/home/a/b-c_1.txt', 'posix')).toBe('/home/a/b-c_1.txt');
	});
	it('single-quotes spaces and escapes quotes', () => {
		expect(quotePath('/a b/c', 'posix')).toBe(`'/a b/c'`);
		expect(quotePath(`/it's`, 'posix')).toBe(`'/it'\\''s'`);
		expect(quotePath('/a$b', 'posix')).toBe(`'/a$b'`);
	});
	it('double-quotes Windows paths when needed', () => {
		expect(quotePath('C:\\Users\\a\\f.txt', 'windows')).toBe('C:\\Users\\a\\f.txt');
		expect(quotePath('C:\\My Files\\f.txt', 'windows')).toBe('"C:\\My Files\\f.txt"');
	});
	it('single-quotes Windows paths PowerShell would expand', () => {
		expect(quotePath('C:\\a\\$(calc).txt', 'windows')).toBe(`'C:\\a\\$(calc).txt'`);
		expect(quotePath('C:\\a\\`x.txt', 'windows')).toBe("'C:\\a\\`x.txt'");
		expect(quotePath('C:\\%TEMP%\\f.txt', 'windows')).toBe(`'C:\\%TEMP%\\f.txt'`);
		expect(quotePath("C:\\it's $x", 'windows')).toBe(`'C:\\it''s $x'`);
	});
	it('picks style by platform', () => {
		expect(pathStyle('Win32')).toBe('windows');
		expect(pathStyle('Linux x86_64')).toBe('posix');
	});
});

describe('typedPaths', () => {
	it('joins with spaces and a trailing space', () => {
		expect(typedPaths(['/a', '/b c'], 'posix')).toBe(`/a '/b c' `);
	});
	it('is empty without paths', () => {
		expect(typedPaths([], 'posix')).toBe('');
	});
});

describe('uri lists', () => {
	it('decodes file URIs and skips comments and other schemes', () => {
		const t = '# c\r\nfile:///home/a/My%20File%C3%A9.png\r\nhttps://x.y/z\r\nfile://localhost/tmp/b\r\nfile://other/tmp/c\r\n';
		expect(parseUriList(t)).toEqual(['/home/a/My Fileé.png', '/tmp/b']);
	});
	it('handles Windows drive URIs and bad escapes', () => {
		expect(parseUriList('file:///C:/Users/a%20b')).toEqual(['C:/Users/a b']);
		expect(parseUriList('file:///a%E0%A4%A')).toEqual([]);
	});
	it('parses gnome-copied-files', () => {
		expect(parseGnomeCopied('copy\nfile:///a%20b\nfile:///c')).toEqual(['/a b', '/c']);
		expect(parseGnomeCopied('cut\nfile:///a')).toEqual(['/a']);
		expect(parseGnomeCopied('file:///a')).toEqual([]);
		expect(parseClipboardFiles('copy\nfile:///a')).toEqual(['/a']);
		expect(parseClipboardFiles('hello')).toEqual([]);
	});
});

describe('decidePaste', () => {
	const none = { files: [], text: null, image: null };
	it('prefers files, then text, then image', () => {
		expect(decidePaste({ files: ['/a'], text: 'x', image: '/i.png' })).toEqual({ kind: 'paths', paths: ['/a'] });
		expect(decidePaste({ ...none, text: 'hi', image: '/i.png' })).toEqual({ kind: 'text', text: 'hi' });
		expect(decidePaste({ ...none, image: '/i.png' })).toEqual({ kind: 'paths', paths: ['/i.png'] });
		expect(decidePaste(none)).toEqual({ kind: 'none' });
	});
	it('turns a pure file:// text into paths, keeps mixed text', () => {
		expect(decidePaste({ ...none, text: 'file:///a%20b\nfile:///c' })).toEqual({ kind: 'paths', paths: ['/a b', '/c'] });
		expect(decidePaste({ ...none, text: 'copy\nfile:///a' })).toEqual({ kind: 'paths', paths: ['/a'] });
		expect(decidePaste({ ...none, text: 'see file:///a\nbye' })).toEqual({ kind: 'text', text: 'see file:///a\nbye' });
		expect(decidePaste({ ...none, text: 'file:///a\nbye' })).toEqual({ kind: 'text', text: 'file:///a\nbye' });
	});
});

describe('control characters', () => {
	it('detects C0, DEL and C1 characters', () => {
		for (const c of ['\n', '\r', '\x1b', '\0', '\x7f', '\x85', '\x9f']) expect(hasControlChars(`/a${c}b`)).toBe(true);
		expect(hasControlChars('/a b/é.txt')).toBe(false);
	});
	it('typedPaths drops unsafe paths and never emits control characters', () => {
		const out = typedPaths(['/ok', '/bad\nrm -rf ~', '/esc\x1b[2J'], 'posix');
		expect(out).toBe('/ok ');
		expect(typedPaths(['/bad\n'], 'posix')).toBe('');
		expect(typedPaths(['C:\\x\r'], 'windows')).toBe('');
	});
	it('uri parsing rejects encoded control characters', () => {
		expect(parseUriList('file:///a%0Ab')).toEqual([]);
		expect(parseUriList('file:///a%1B%5B2Jb')).toEqual([]);
		expect(parseUriList('file:///a%85b')).toEqual([]);
		expect(parseUriList('file:///a%20b\nfile:///c%0Dd')).toEqual(['/a b']);
	});
});

describe('dropTarget / isPasteKey', () => {
	const hosts = [{ id: 1, rect: { left: 0, top: 0, right: 100, bottom: 50 } }];
	it('hits inside only', () => {
		expect(dropTarget(hosts, 10, 10)?.id).toBe(1);
		expect(dropTarget(hosts, 100, 10)).toBeNull();
	});
	const k = (o: object) => ({ key: 'V', code: undefined as string | undefined, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...o });
	it('matches the paste shortcut per platform', () => {
		expect(isPasteKey(k({ ctrlKey: true, shiftKey: true }), false)).toBe(true);
		expect(isPasteKey(k({ ctrlKey: true }), false)).toBe(false);
		expect(isPasteKey(k({ metaKey: true, shiftKey: true }), false)).toBe(false);
		expect(isPasteKey(k({ metaKey: true, shiftKey: true, key: 'v' }), true)).toBe(true);
		expect(isPasteKey(k({ ctrlKey: true, shiftKey: true }), true)).toBe(true);
		expect(isPasteKey(k({ metaKey: true, ctrlKey: true, shiftKey: true }), true)).toBe(false);
	});
	it('leaves plain Cmd+V to the native paste', () => {
		expect(isPasteKey(k({ metaKey: true, key: 'v' }), true)).toBe(false);
		expect(isPasteKey(k({ metaKey: true }), true)).toBe(false);
	});
	it('accepts the physical V key on non-Latin layouts', () => {
		expect(isPasteKey(k({ ctrlKey: true, shiftKey: true, key: 'М', code: 'KeyV' }), false)).toBe(true);
		expect(isPasteKey(k({ metaKey: true, shiftKey: true, key: 'М', code: 'KeyV' }), true)).toBe(true);
		expect(isPasteKey(k({ ctrlKey: true, shiftKey: true, key: 'М', code: 'KeyC' }), false)).toBe(false);
	});
});

describe('paneToFocus', () => {
	it('focuses only a different pane under the cursor', () => {
		expect(paneToFocus('p2', 'p1')).toBe('p2');
		expect(paneToFocus('p1', 'p1')).toBeNull();
		expect(paneToFocus(null, 'p1')).toBeNull();
	});
});
