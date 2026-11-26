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
		const body = name && hljs.getLanguage(name) ? hljs.highlight(t.content, { language: name, ignoreIllegals: true }).value : md.utils.escapeHtml(t.content);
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

export * from './links';
