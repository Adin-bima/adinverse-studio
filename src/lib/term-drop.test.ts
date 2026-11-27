import { describe, expect, it } from 'vitest';
import {
	decidePaste,
	dropTarget,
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

describe('dropTarget / isPasteKey', () => {
	const hosts = [{ id: 1, rect: { left: 0, top: 0, right: 100, bottom: 50 } }];
	it('hits inside only', () => {
		expect(dropTarget(hosts, 10, 10)?.id).toBe(1);
		expect(dropTarget(hosts, 100, 10)).toBeNull();
	});
	const k = (o: object) => ({ key: 'V', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...o });
	it('matches the paste shortcut per platform', () => {
		expect(isPasteKey(k({ ctrlKey: true, shiftKey: true }), false)).toBe(true);
		expect(isPasteKey(k({ ctrlKey: true }), false)).toBe(false);
		expect(isPasteKey(k({ metaKey: true, key: 'v' }), true)).toBe(true);
		expect(isPasteKey(k({ metaKey: true, key: 'v' }), false)).toBe(false);
	});
});

describe('paneToFocus', () => {
	it('focuses only a different pane under the cursor', () => {
		expect(paneToFocus('p2', 'p1')).toBe('p2');
		expect(paneToFocus('p1', 'p1')).toBeNull();
		expect(paneToFocus(null, 'p1')).toBeNull();
	});
});
