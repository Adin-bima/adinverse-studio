import { planPatch } from './block-patch';
import type { Block } from './markdown';

/** A block on the page: its element and the line it started on when placed. */
export type Placed = { key: string; start: number; el: Element };

/** Replaces the article's content with all blocks. Null when blocks and elements do not pair up. */
export function mountBlocks(article: HTMLElement, blocks: Block[]): Placed[] | null {
	article.innerHTML = blocks.map((b) => b.html).join('');
	const els = article.children;
	if (els.length !== blocks.length) return null;
	return blocks.map((b, i) => ({ key: b.key, start: b.start, el: els[i] }));
}

function shiftLines(el: Element, delta: number) {
	const shift = (x: Element) => {
		const s = x.getAttribute('data-line-start');
		const e = x.getAttribute('data-line-end');
		if (s !== null) x.setAttribute('data-line-start', String(Number(s) + delta));
		if (e !== null) x.setAttribute('data-line-end', String(Number(e) + delta));
	};
	shift(el);
	for (const x of el.querySelectorAll('[data-line-start]')) shift(x);
}

/**
 * Updates the article from `prev` to `next`, keeping the elements of unchanged blocks (their
 * images, diagrams and layout) and creating only changed ones. Falls back to a full mount when
 * most blocks changed. Null when blocks and elements do not pair up.
 */
export function patchBlocks(article: HTMLElement, prev: Placed[], next: Block[]): Placed[] | null {
	const plan = planPatch(
		prev.map((p) => p.key),
		next.map((b) => b.key)
	);
	const kept = plan.reduce((n, i) => n + (i >= 0 ? 1 : 0), 0);
	if (kept * 2 < next.length) return mountBlocks(article, next);
	const used = new Set(plan);
	const tpl = document.createElement('template');
	const placed: Placed[] = [];
	for (let j = 0; j < next.length; j++) {
		const b = next[j];
		const i = plan[j];
		if (i >= 0) {
			const old = prev[i];
			if (old.start !== b.start) shiftLines(old.el, b.start - old.start);
			placed.push({ key: b.key, start: b.start, el: old.el });
			continue;
		}
		tpl.innerHTML = b.html;
		if (tpl.content.children.length !== 1) return mountBlocks(article, next);
		placed.push({ key: b.key, start: b.start, el: tpl.content.firstElementChild! });
	}
	prev.forEach((p, i) => used.has(i) || p.el.remove());
	let cursor = article.firstElementChild;
	for (const { el } of placed) {
		if (el === cursor) cursor = cursor.nextElementSibling;
		else article.insertBefore(el, cursor);
	}
	return placed;
}
