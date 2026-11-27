import { readdirSync, readFileSync } from 'node:fs';
import { expect, test } from 'vitest';

const dir = new URL('../components/', import.meta.url);

/** Opening tag and content of each <button> (attribute expressions may contain `>`). */
function buttons(src: string): { tag: string; body: string }[] {
	const out: { tag: string; body: string }[] = [];
	let i = 0;
	while ((i = src.indexOf('<button', i)) >= 0) {
		let j = i;
		let depth = 0;
		for (; j < src.length; j++) {
			const c = src[j];
			if (c === '{') depth++;
			else if (c === '}') depth--;
			else if (c === '>' && depth === 0) break;
		}
		const end = src.indexOf('</button>', j);
		out.push({ tag: src.slice(i, j + 1), body: src.slice(j + 1, end) });
		i = end;
	}
	return out;
}

test('every icon-only button uses the icon-btn class (no UA padding, centred svg)', () => {
	const missing: string[] = [];
	let iconOnly = 0;
	for (const f of readdirSync(dir).filter((n) => n.endsWith('.svelte'))) {
		const src = readFileSync(new URL(f, dir), 'utf8');
		for (const b of buttons(src)) {
			if (!b.body.includes('<HugeiconsIcon')) continue;
			const text = b.body.replace(/<HugeiconsIcon[^>]*\/>/g, '').replace(/\s+/g, '');
			if (text) continue;
			iconOnly++;
			if (!/class="[^"]*\bicon-btn\b/.test(b.tag)) missing.push(`${f}: ${b.tag.slice(0, 60)}`);
		}
	}
	expect(missing).toEqual([]);
	expect(iconOnly).toBeGreaterThanOrEqual(13);
});

test('theme defines icon-btn without padding and with a block svg', () => {
	const css = readFileSync(new URL('../theme.css', import.meta.url), 'utf8');
	expect(css).toMatch(/\.icon-btn \{[^}]*padding: 0;[^}]*line-height: 0;/);
	expect(css).toMatch(/\.icon-btn > svg \{\s*display: block;/);
});
