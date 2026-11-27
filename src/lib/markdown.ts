import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import css from 'highlight.js/lib/languages/css';
import diff from 'highlight.js/lib/languages/diff';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import markdown from 'highlight.js/lib/languages/markdown';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';
import MarkdownIt from 'markdown-it';
import taskLists from 'markdown-it-task-lists';
import { Lru } from './lru';

hljs.registerLanguage('bash', bash);
hljs.registerLanguage('css', css);
hljs.registerLanguage('diff', diff);
hljs.registerLanguage('javascript', javascript);
hljs.registerLanguage('json', json);
hljs.registerLanguage('markdown', markdown);
hljs.registerLanguage('python', python);
hljs.registerLanguage('rust', rust);
hljs.registerLanguage('typescript', typescript);
hljs.registerLanguage('xml', xml);
hljs.registerLanguage('yaml', yaml);
const ALIASES: Record<string, string> = { sh: 'bash', shell: 'bash', zsh: 'bash', ts: 'typescript', js: 'javascript', py: 'python', rs: 'rust', yml: 'yaml', html: 'xml', md: 'markdown' };

// Highlighting is most of the render time; unchanged blocks reuse their output on reload.
// Bounded: 500 blocks or ~2M characters of code plus markup.
const highlighted = new Lru<string, string>({ maxEntries: 500, maxWeight: 2_000_000, weigh: (k, v) => k.length + v.length });

function highlight(code: string, language: string): string {
	const k = `${language}\0${code}`;
	let out = highlighted.get(k);
	if (out === undefined) {
		out = hljs.highlight(code, { language, ignoreIllegals: true }).value;
		highlighted.set(k, out);
	}
	return out;
}

export function createRenderer(): MarkdownIt {
	const md = new MarkdownIt({ html: false, linkify: true });
	md.use(taskLists, { enabled: false });

	// Every opening block (and fence) records the 1-based source lines it covers.
	md.core.ruler.push('source_lines', (state) => {
		for (const t of state.tokens) {
			if (t.map && (t.nesting === 1 || t.type === 'fence' || t.type === 'code_block' || t.type === 'hr')) {
				t.attrSet('data-line-start', String(t.map[0] + 1));
				t.attrSet('data-line-end', String(t.map[1]));
			}
		}
	});

	md.renderer.rules.fence = (tokens, i, _opts, _env, slf) => {
		const t = tokens[i];
		const lang = (t.info.trim().split(/\s+/)[0] ?? '').toLowerCase();
		const attrs = slf.renderAttrs(t);
		if (lang === 'mermaid') return `<div class="mermaid"${attrs} data-src="${md.utils.escapeHtml(t.content)}"></div>\n`;
		const name = ALIASES[lang] ?? lang;
		const body = name && hljs.getLanguage(name) ? highlight(t.content, name) : md.utils.escapeHtml(t.content);
		const cls = name ? ` language-${md.utils.escapeHtml(name)}` : '';
		return `<pre${attrs}><code class="hljs${cls}">${body}</code></pre>\n`;
	};

	// Images load through the backend (inside the root only), never straight from the file's path.
	md.renderer.rules.image = (tokens, i, _opts, _env, slf) => {
		const t = tokens[i];
		const src = t.attrGet('src') ?? '';
		t.attrs = (t.attrs ?? []).filter(([k]) => k !== 'src');
		t.attrSet('data-src', src);
		t.attrSet('alt', slf.renderInlineAsText(t.children ?? [], _opts, _env));
		return `<img${slf.renderAttrs(t)}>`;
	};
	return md;
}

let shared: MarkdownIt | null = null;
export function render(src: string): string {
	return (shared ??= createRenderer()).render(src);
}

/** One top-level block: `key` is its source, `start` its first line. */
export type Block = { key: string; html: string; start: number };

/**
 * A rendered document. `refs` is the file's link reference definitions as JSON: block keys hold
 * only block source, so blocks may be kept across renders only while `refs` is unchanged.
 */
export type Doc = { refs: string; blocks: Block[] };

/**
 * The document as top-level blocks whose HTML, joined, is exactly `render(src)`. Blocks with the
 * same key render the same apart from their line numbers, so a view can keep them on a reload.
 */
export function renderBlocks(src: string): Doc {
	const md = (shared ??= createRenderer());
	const env: { references?: unknown } = {};
	const tokens = md.parse(src, env);
	const lines = src.split(/\r\n?|\n/);
	// Reference links resolve against definitions anywhere in the file.
	const refs = env.references && Object.keys(env.references).length ? JSON.stringify(env.references) : '';
	const out: Block[] = [];
	for (let i = 0; i < tokens.length; i++) {
		const t = tokens[i];
		// An opening token's block runs to its closing token at the same level.
		let j = i;
		if (t.nesting === 1) {
			j++;
			while (j < tokens.length - 1 && !(tokens[j].nesting === -1 && tokens[j].level === t.level)) j++;
		}
		const html = md.renderer.render(tokens.slice(i, j + 1), md.options, env);
		const start = t.map ? t.map[0] + 1 : (out.at(-1)?.start ?? 1);
		const body = t.map ? lines.slice(t.map[0], t.map[1]).join('\n') : html;
		out.push({ key: body, html, start });
		i = j;
	}
	return { refs, blocks: out };
}

// Rendered documents by viewer key, so a tab switch or remount of an unchanged file skips
// markdown-it. The entry keeps the text itself: a hit needs the exact same text, never only a
// matching hash. Bounded: 20 documents or ~8M characters of text, HTML and block source.
const docs = new Lru<string, { text: string; doc: Doc }>({
	maxEntries: 20,
	maxWeight: 8_000_000,
	weigh: (_k, v) => v.text.length + v.doc.refs.length + v.doc.blocks.reduce((n, b) => n + b.html.length + b.key.length, 0)
});

/** The rendered document for `text` of the file `id` (root + rel), from the cache when the text is unchanged. */
export function docBlocks(id: string, text: string): Doc {
	const hit = docs.get(id);
	if (hit && hit.text === text) return hit.doc;
	const doc = renderBlocks(text);
	docs.set(id, { text, doc });
	return doc;
}

export * from './links';
