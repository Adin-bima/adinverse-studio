import { describe, expect, test, vi } from 'vitest';
import { blockLines, docBlocks, headingId, isSafeExternal, pendingAnchors, render, renderBlocks, resolveLink, slug } from './markdown';

describe('markdown render', () => {
	test('blocks carry source lines', () => {
		const html = render('# T\n\npara one\nstill one\n\n- a\n- b\n\n```ts\nx\n```\n');
		expect(html).toContain('<h1 data-line-start="1" data-line-end="1">');
		expect(html).toContain('<p data-line-start="3" data-line-end="4">');
		expect(html).toMatch(/<pre[^>]*data-line-start="9" data-line-end="11"/);
	});
	test('raw html is not rendered', () => {
		const html = render('<script>x</script>\n\n<img src=x onerror=alert(1)>');
		expect(html).not.toContain('<script>');
		expect(html).not.toContain('<img src=x');
	});
	test('mermaid fence becomes a lazy node', () => {
		const html = render('```mermaid\ngraph TD;A-->"<b>"\n```');
		expect(html).toContain('class="mermaid"');
		expect(html).toContain('data-src="graph TD;A--&gt;&quot;&lt;b&gt;&quot;');
		expect(html).not.toContain('<b>');
	});
	test('task list checkboxes are disabled', () => {
		const html = render('- [x] done');
		expect(html).toContain('type="checkbox"');
		expect(html).toContain('disabled');
	});
	test('code is highlighted and escaped', () => {
		const html = render('```ts\nconst a = "<x>";\n```');
		expect(html).toContain('hljs-keyword');
		expect(html).not.toContain('<x>');
	});
	test('unknown fence language still renders escaped', () => {
		expect(render('```zzz\n<i>\n```')).toContain('&lt;i&gt;');
	});
	test('javascript links are not linked', () => {
		expect(render('[x](javascript:alert(1))')).not.toContain('href="javascript');
	});
	test('images keep their path in data-src and have no src', () => {
		const html = render('![alt](pic/a.png)');
		expect(html).toContain('data-src="pic/a.png"');
		expect(html).not.toMatch(/\ssrc=/);
	});
});

describe('resolveLink', () => {
	test('relative links resolve against current file', () => {
		expect(resolveLink('docs/a/x.md', '../b.md#h')).toEqual({ kind: 'file', rel: 'docs/b.md', anchor: 'h' });
		expect(resolveLink('x.md', 'y/z.md')).toEqual({ kind: 'file', rel: 'y/z.md' });
		expect(resolveLink('a/x.md', './y.md')).toEqual({ kind: 'file', rel: 'a/y.md' });
	});
	test('external and anchors', () => {
		expect(resolveLink('x.md', 'https://e.com')).toEqual({ kind: 'external', url: 'https://e.com' });
		expect(resolveLink('x.md', 'mailto:a@b.c')).toEqual({ kind: 'external', url: 'mailto:a@b.c' });
		expect(resolveLink('x.md', '#sec')).toEqual({ kind: 'anchor', id: 'sec' });
	});
	test('escaping root is kept for the backend to reject', () => {
		expect(resolveLink('x.md', '../../y.md')).toEqual({ kind: 'file', rel: '../../y.md' });
	});
	test('percent-encoding is decoded, query dropped', () => {
		expect(resolveLink('x.md', 'a%20b.md?v=1')).toEqual({ kind: 'file', rel: 'a b.md' });
	});
	test('other schemes are never external', () => {
		expect(resolveLink('x.md', 'javascript:alert(1)').kind).toBe('file');
	});
});

describe('helpers', () => {
	test('isSafeExternal', () => {
		expect(isSafeExternal('https://a.b')).toBe(true);
		expect(isSafeExternal('http://a.b')).toBe(true);
		expect(isSafeExternal('mailto:a@b.c')).toBe(true);
		expect(isSafeExternal('javascript:alert(1)')).toBe(false);
		expect(isSafeExternal('file:///etc/passwd')).toBe(false);
	});
	test('slug', () => {
		expect(slug('Hello, World! 2')).toBe('hello-world-2');
	});
	test('blockLines reads the nearest block', () => {
		const el = { closest: (sel: string) => (sel === '[data-line-start]' ? { getAttribute: (n: string) => (n === 'data-line-start' ? '3' : '5') } : null) };
		expect(blockLines(el as unknown as Element)).toEqual([3, 5]);
		expect(blockLines({ closest: () => null } as unknown as Element)).toBeNull();
	});
});

describe('anchors', () => {
	test('heading ids are prefixed per scope', () => {
		expect(headingId('1', slug('Hello World'))).toBe('md-1-hello-world');
		expect(headingId('2', 'explorer')).not.toBe('explorer');
		expect(headingId('1', 'a')).not.toBe(headingId('2', 'a'));
	});
	test('file link anchor is parsed and decoded', () => {
		expect(resolveLink('a.md', 'b.md#Fix%20Me')).toEqual({ kind: 'file', rel: 'b.md', anchor: 'Fix Me' });
	});
	test('pending anchors are consumed by key', () => {
		pendingAnchors.set('/r\nb.md', 'x');
		expect(pendingAnchors.get('/r\nb.md')).toBe('x');
		pendingAnchors.delete('/r\nb.md');
		expect(pendingAnchors.has('/r\nb.md')).toBe(false);
	});
});

describe('highlight cache', () => {
	test('an unchanged code block is highlighted once across renders', async () => {
		const { default: hljs } = await import('highlight.js/lib/core');
		const spy = vi.spyOn(hljs, 'highlight');
		const code = 'const cacheProbe = 1;';
		const a = render('# a\n\n```ts\n' + code + '\n```\n');
		const b = render('# b changed\n\nmore\n\n```ts\n' + code + '\n```\n');
		expect(spy.mock.calls.filter((c) => c[0] === code + '\n')).toHaveLength(1);
		const body = (h: string) => h.slice(h.indexOf('<code'));
		expect(body(b)).toBe(body(a));
		spy.mockRestore();
	});
	test('same code in another language is highlighted separately', () => {
		const a = render('```ts\nlet x = 1\n```');
		const b = render('```python\nlet x = 1\n```');
		expect(a).toContain('language-typescript');
		expect(b).toContain('language-python');
	});
});

const RICH = [
	'Title',
	'=====',
	'',
	'para with [ref link][r] and https://example.com',
	'',
	'- tight a',
	'- tight b',
	'  - nested',
	'',
	'1. loose',
	'',
	'2. loose two',
	'',
	'> quote',
	'> - in list',
	'',
	'- [x] task',
	'- [ ] open',
	'',
	'| a | b |',
	'|---|---|',
	'| 1 | 2 |',
	'',
	'```ts',
	'const a = "<x>";',
	'```',
	'',
	'```mermaid',
	'graph TD;A-->B',
	'```',
	'',
	'    indented code',
	'',
	'***',
	'',
	'<b>raw</b>',
	'',
	'![img](a.png)',
	'',
	'[r]: https://example.com/r',
	''
].join('\n');

describe('document blocks', () => {
	test('blocks joined are exactly the full render', () => {
		const { blocks } = renderBlocks(RICH);
		expect(blocks.map((b) => b.html).join('')).toBe(render(RICH));
		expect(blocks.length).toBeGreaterThan(10);
		expect(blocks[0].start).toBe(1);
		for (const b of blocks) expect(b.html).toContain(`data-line-start="${b.start}"`);
	});
	test('CRLF text keeps line numbers and keys', () => {
		const crlf = RICH.replace(/\n/g, '\r\n');
		expect(renderBlocks(crlf).blocks.map((b) => [b.key, b.start])).toEqual(renderBlocks(RICH).blocks.map((b) => [b.key, b.start]));
	});
	test('keys depend on block source, not position', () => {
		const a = renderBlocks('# H\n\npara\n').blocks;
		const b = renderBlocks('intro\n\n\n# H\n\npara\n').blocks;
		expect(b.slice(1).map((x) => x.key)).toEqual(a.map((x) => x.key));
		expect(b[2].start).toBe(a[1].start + 3);
	});
	test('a changed reference definition changes refs; block keys are source only', () => {
		const a = renderBlocks('[x][r]\n\n[r]: /a\n');
		const b = renderBlocks('[x][r]\n\n[r]: /b\n');
		expect(a.blocks[0].key).toBe('[x][r]');
		expect(a.refs).toContain('/a');
		expect(a.refs).not.toBe(b.refs);
		expect(b.blocks[0].html).toContain('href="/b"');
		expect(renderBlocks('plain\n').refs).toBe('');
	});
});

describe('document cache', () => {
	test('same file and text parses once; changed text parses again', async () => {
		const { default: MarkdownIt } = await import('markdown-it');
		const spy = vi.spyOn(MarkdownIt.prototype, 'parse');
		const a = docBlocks('r\nx.md', '# one\n');
		expect(docBlocks('r\nx.md', '# one\n')).toBe(a);
		expect(spy).toHaveBeenCalledTimes(1);
		const b = docBlocks('r\nx.md', '# two\n');
		expect(b.blocks[0].html).toContain('two');
		expect(spy).toHaveBeenCalledTimes(2);
		expect(docBlocks('r\ny.md', '# one\n')).toEqual(a);
		expect(spy).toHaveBeenCalledTimes(3);
		spy.mockRestore();
	});
	test('a hit needs the exact text, not only the same length', () => {
		const a = docBlocks('r\nz.md', 'abc\n');
		const b = docBlocks('r\nz.md', 'abd\n');
		expect(b).not.toBe(a);
		expect(b.blocks[0].html).toContain('abd');
	});
});
