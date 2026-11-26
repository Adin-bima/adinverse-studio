import { expect, test } from 'vitest';
import type { Crop } from './crop';
import { absPath, findPaths, paneSlice, relInRoot, rowText } from './term-links';

const NO_CROP: Crop = { left: 0, top: 0, right: 0, bottom: 0, ptyCols: 0, ptyRows: 0 };

test('finds paths with line and col, skips urls', () => {
	expect(findPaths('error at src/a.ts:42:7 see docs/x.md')).toEqual([
		{ start: 9, end: 22, path: 'src/a.ts', line: 42, col: 7 },
		{ start: 27, end: 36, path: 'docs/x.md' }
	]);
	expect(findPaths('open https://x.dev/a/b.md now')).toEqual([]);
});

test('pane slice keeps only the pane columns', () => {
	const line = 'LEFT PANE TEXT src/a.ts | right/b.ts:3';
	expect(paneSlice(line, { x: 0, y: 0, width: 23, height: 1 }, NO_CROP)).toEqual({ text: 'LEFT PANE TEXT src/a.ts', offset: 0 });
	expect(paneSlice(line, { x: 26, y: 0, width: 12, height: 1 }, NO_CROP).text).toBe('right/b.ts:3');
});

test('suffix forms, bare names, prefixes, punctuation', () => {
	expect(findPaths('src/a.ts(3,9)')).toEqual([{ start: 0, end: 13, path: 'src/a.ts', line: 3, col: 9 }]);
	expect(findPaths('see README.md.')).toEqual([{ start: 4, end: 13, path: 'README.md' }]);
	expect(findPaths('./a/b ../c/d.rs:5 ~/x/y')[1]).toMatchObject({ path: '../c/d.rs', line: 5 });
	expect(findPaths('/etc/hosts')[0].path).toBe('/etc/hosts');
	expect(findPaths('version 1.2.3 and 10/20')).toEqual([{ start: 18, end: 23, path: '10/20' }]);
	expect(findPaths('file:///a/b.md')).toEqual([]);
	expect(findPaths('a.ts:12')[0]).toMatchObject({ path: 'a.ts', line: 12 });
});

test('row text maps characters to cells across wide glyphs', () => {
	const cells = [
		{ getChars: () => 'a', getWidth: () => 1 },
		{ getChars: () => '\u6f22', getWidth: () => 2 },
		{ getChars: () => '', getWidth: () => 0 },
		{ getChars: () => '', getWidth: () => 1 },
		{ getChars: () => 'b', getWidth: () => 1 }
	];
	expect(rowText((x) => cells[x], 5)).toEqual({ text: 'a\u6f22 b', cellOf: [0, 1, 3, 4] });
});

test('paths resolve against pane cwd and must stay in the root', () => {
	expect(relInRoot('src/a.ts', '/w/app', '/w/app')).toBe('src/a.ts');
	expect(relInRoot('a.ts', '/w/app/src', '/w/app')).toBe('src/a.ts');
	expect(relInRoot('../x.ts', '/w/app/src', '/w/app')).toBe('x.ts');
	expect(relInRoot('../../x.ts', '/w/app/src', '/w/app')).toBeNull();
	expect(relInRoot('/w/app/lib/b.ts', '/other', '/w/app')).toBe('lib/b.ts');
	expect(relInRoot('/etc/passwd', '/w/app', '/w/app')).toBeNull();
	expect(relInRoot('/w/app/../x', '/w/app', '/w/app')).toBeNull();
	expect(relInRoot('~/a/b', '/w/app', '/w/app')).toBeNull();
	expect(relInRoot('a.ts', null, '/w/app')).toBe('a.ts');
	expect(relInRoot('src\\a.ts', 'C:\\w\\app', 'C:\\w\\app')).toBe('src/a.ts');
	expect(relInRoot('a.ts', 'C:\\w\\app\\src', 'c:\\w\\app')).toBe('src/a.ts');
});

test('windows paths are linkified only in windows mode', () => {
	expect(findPaths('src\\a.ts(3,9)', true)).toEqual([{ start: 0, end: 13, path: 'src\\a.ts', line: 3, col: 9 }]);
	expect(findPaths('at C:\\x\\a.ts:12', true)[0]).toMatchObject({ path: 'C:\\x\\a.ts', line: 12 });
	expect(findPaths('src\\a.ts(3,9)')).toEqual([]);
	expect(findPaths('src/a.ts:1', true)[0]).toMatchObject({ path: 'src/a.ts', line: 1 });
});

test('absolute preview path', () => {
	expect(absPath('../x.ts', '/w/app/src', '/w/app')).toBe('/w/app/x.ts');
	expect(absPath('a.ts', null, '/w/app')).toBe('/w/app/a.ts');
	expect(absPath('C:\\a\\b.ts', '/x', '/w')).toBe('C:/a/b.ts');
	expect(absPath('~/a', '/x', '/w')).toBeNull();
});
