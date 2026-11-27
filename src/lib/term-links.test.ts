import { expect, test } from 'vitest';
import type { Crop } from './crop';
import { absPath, findPaths, hitAtCell, oscTarget, paneSlice, pathCandidates, relInRoot, routeFor, rowText, swallowsMouse } from './term-links';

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

test('OSC 8 file URIs decode to a local path, other schemes are not files', () => {
	expect(oscTarget('file:///w/app/a%20b/c.md')).toEqual({ kind: 'file', path: '/w/app/a b/c.md' });
	expect(oscTarget('file://localhost/w/app/x.ts')).toEqual({ kind: 'file', path: '/w/app/x.ts' });
	expect(oscTarget('FILE:///C:/w/app/x.ts')).toEqual({ kind: 'file', path: 'C:/w/app/x.ts' });
	expect(oscTarget('file:///C%3A/w/x.ts')).toEqual({ kind: 'file', path: 'C:/w/x.ts' });
	expect(oscTarget('file:///w/a.ts#L12')).toEqual({ kind: 'file', path: '/w/a.ts', line: 12 });
	expect(oscTarget('file:///w/a.ts#L12-L20')).toEqual({ kind: 'file', path: '/w/a.ts', line: 12, lineEnd: 20 });
	expect(oscTarget('file:///w/a.ts?x=1')).toEqual({ kind: 'file', path: '/w/a.ts' });
	// Another host, a broken escape or control characters: never a local file.
	expect(oscTarget('file://evil.example/w/a.ts')).toEqual({ kind: 'other' });
	expect(oscTarget('file:///w/%E0%A4%A')).toEqual({ kind: 'other' });
	expect(oscTarget('file:///w/a%0A.ts')).toEqual({ kind: 'other' });
	expect(oscTarget('file:relative/a.ts')).toEqual({ kind: 'other' });
	expect(oscTarget('file:////server/share/a.md')).toEqual({ kind: 'other' });
	expect(oscTarget('file:///%2Fserver/share')).toEqual({ kind: 'other' });
	expect(oscTarget('https://x.dev/a')).toEqual({ kind: 'web', url: 'https://x.dev/a' });
	expect(oscTarget('HTTP://x.dev')).toEqual({ kind: 'web', url: 'HTTP://x.dev' });
	for (const u of ['mailto:a@b.c', 'javascript:alert(1)', 'smb://h/s', 'vscode://file/a', '']) expect(oscTarget(u)).toEqual({ kind: 'other' });
});

test('plain "Wrote N lines to" text links the path', () => {
	expect(findPaths('Wrote 21 lines to .superpowers/sdd/x/task-14-brief.md')).toEqual([
		{ start: 18, end: 53, path: '.superpowers/sdd/x/task-14-brief.md' }
	]);
	expect(findPaths('Read 40 lines from src/lib/a.ts')[0]).toMatchObject({ path: 'src/lib/a.ts' });
});

const paths = (t: string) => findPaths(t).map((h) => h.path);

test('agent output formats', () => {
	expect(findPaths('see @src/foo.ts now')).toEqual([{ start: 5, end: 15, path: 'src/foo.ts' }]);
	for (const tool of ['Read', 'Update', 'Write', 'Edit']) expect(paths(`● ${tool}(src/foo.ts)`)).toEqual(['src/foo.ts']);
	expect(paths('● src/foo.ts')).toEqual(['src/foo.ts']);
	expect(paths('edit `src/foo.ts` first')).toEqual(['src/foo.ts']);
	expect(paths('[the file](docs/x.md) and [y](src/y.ts).')).toEqual(['docs/x.md', 'src/y.ts']);
	expect(findPaths('open file:///w/app/a%20b.md now')).toEqual([{ start: 5, end: 27, path: '/w/app/a b.md' }]);
	expect(findPaths('file://localhost/w/x.ts#L3-L9')[0]).toMatchObject({ path: '/w/x.ts', line: 3, lineEnd: 9 });
	expect(findPaths('file:///C:/w/x.ts', true)[0]).toMatchObject({ path: 'C:/w/x.ts' });
	expect(findPaths('open file:////server/share/a.md')).toEqual([]);
	expect(findPaths('at file:///w/a.ts:12:3')[0]).toMatchObject({ path: '/w/a.ts', line: 12, col: 3 });
	expect(findPaths('Wrote 3 lines to docs/x.md')[0]).toMatchObject({ path: 'docs/x.md' });
});

test('positions and line ranges', () => {
	expect(findPaths('src/a.ts:12')[0]).toMatchObject({ path: 'src/a.ts', line: 12 });
	expect(findPaths('src/a.ts:12:5')[0]).toMatchObject({ path: 'src/a.ts', line: 12, col: 5 });
	expect(findPaths('src/a.ts:12-20')[0]).toEqual({ start: 0, end: 14, path: 'src/a.ts', line: 12, lineEnd: 20 });
	expect(findPaths('src/a.ts#L12')[0]).toEqual({ start: 0, end: 12, path: 'src/a.ts', line: 12 });
	expect(findPaths('src/a.ts#L12-L20')[0]).toMatchObject({ line: 12, lineEnd: 20 });
	expect(findPaths('src/a.py line 12')[0]).toEqual({ start: 0, end: 16, path: 'src/a.py', line: 12 });
	expect(findPaths('File "src/a.py", line 7, in f')[0]).toMatchObject({ path: 'src/a.py', line: 7 });
	// A backwards range is just its first line.
	expect(findPaths('src/a.ts:20-12')[0]).toMatchObject({ line: 20 });
	expect(findPaths('src/a.ts:20-12')[0].lineEnd).toBeUndefined();
});

test('trailing punctuation is not part of the path', () => {
	for (const p of ['.', ',', ';', ':', ')', ']', "'", '"', '.)', '").']) {
		const t = `see (src/foo.ts${p}`;
		expect(findPaths(t)[0]).toMatchObject({ path: 'src/foo.ts', end: 15 });
	}
	expect(findPaths('src/a.ts:12.')[0]).toMatchObject({ path: 'src/a.ts', line: 12, end: 11 });
	expect(findPaths('open file:///w/a.md).')[0]).toMatchObject({ path: '/w/a.md', end: 19 });
});

test('linear time on long hostile lines', () => {
	const lines = [
		'a'.repeat(10000),
		'a.'.repeat(5000),
		'a/'.repeat(5000),
		'-'.repeat(10000),
		'@'.repeat(10000),
		'file://' + '/a'.repeat(5000),
		'file:///'.repeat(1250),
		'a.ts:1-'.repeat(1400),
		'x line '.repeat(1400),
		'#L1-'.repeat(2500)
	];
	for (const l of lines) findPaths(l);
	for (const l of lines) {
		const t = performance.now();
		findPaths(l);
		findPaths(l, true);
		// Linear: about a millisecond on a dev machine; the bound leaves room for a loaded CI box.
		expect(performance.now() - t, l.slice(0, 12)).toBeLessThan(50);
	}
});

test('candidates: pane cwd, then the root; bare names only against the cwd', () => {
	expect(pathCandidates('src/a.ts', '/w/app/pkg', '/w/app')).toEqual(['pkg/src/a.ts', 'src/a.ts']);
	expect(pathCandidates('src/a.ts', '/w/app', '/w/app')).toEqual(['src/a.ts']);
	expect(pathCandidates('README.md', '/w/app/pkg', '/w/app')).toEqual(['pkg/README.md']);
	expect(pathCandidates('README.md', null, '/w/app')).toEqual(['README.md']);
	expect(pathCandidates('src/a.ts', '/elsewhere', '/w/app')).toEqual(['src/a.ts']);
	expect(pathCandidates('/w/app/x/y.ts', '/w/app/pkg', '/w/app')).toEqual(['x/y.ts']);
	expect(pathCandidates('/etc/passwd', '/w/app', '/w/app')).toEqual([]);
	expect(pathCandidates('/w/app', '/w/app', '/w/app')).toEqual(['']);
	expect(pathCandidates('../../x/y', '/w/app/pkg', '/w/app')).toEqual([]);
});

test('files go to the viewer, folders to the explorer', () => {
	expect(routeFor('file')).toEqual({ viewer: true, reveal: true });
	expect(routeFor('dir')).toEqual({ viewer: false, reveal: true });
	expect(routeFor('other')).toEqual({ viewer: false, reveal: false });
});

test('every Ctrl/Cmd mouse press is ours; plain clicks and secondary clicks are not', () => {
	const ev = (button: number, ctrlKey = false, metaKey = false) => ({ button, ctrlKey, metaKey });
	for (const b of [0, 1, 3, 4]) {
		expect(swallowsMouse(ev(b, true), false)).toBe(true);
		expect(swallowsMouse(ev(b, false, true), false)).toBe(true);
		expect(swallowsMouse(ev(b, false, true), true)).toBe(true);
		expect(swallowsMouse(ev(b), false)).toBe(false);
		expect(swallowsMouse(ev(b), true)).toBe(false);
	}
	// Right button: the pane menu. macOS Ctrl+primary: its secondary click, as before.
	expect(swallowsMouse(ev(2, true), false)).toBe(false);
	expect(swallowsMouse(ev(0, true), true)).toBe(false);
	expect(swallowsMouse(ev(0, true, true), true)).toBe(false);
	expect(swallowsMouse(ev(1, true), true)).toBe(true);
});

test('the path under a clicked cell, without any prior hover', () => {
	const text = 'Wrote 3 lines to docs/x.md and src/a.ts:4';
	const cellOf = [...text].map((_, i) => i);
	const hits = findPaths(text);
	expect(hitAtCell(hits, cellOf, 17)?.path).toBe('docs/x.md');
	expect(hitAtCell(hits, cellOf, 25)?.path).toBe('docs/x.md');
	expect(hitAtCell(hits, cellOf, 40)).toMatchObject({ path: 'src/a.ts', line: 4 });
	expect(hitAtCell(hits, cellOf, 27)).toBeNull();
	expect(hitAtCell(hits, cellOf, 3)).toBeNull();
	// Wide glyph before the path: cells, not string indexes.
	const wide = findPaths('\u6f22 a/b.ts');
	expect(hitAtCell(wide, [0, 2, 3, 4, 5, 6, 7, 8], 3)?.path).toBe('a/b.ts');
	expect(hitAtCell(wide, [0, 2, 3, 4, 5, 6, 7, 8], 2)).toBeNull();
});
