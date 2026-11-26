import { describe, expect, test } from 'vitest';
import { blockLines, headingId, isSafeExternal, pendingAnchors, render, resolveLink, slug } from './markdown';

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
