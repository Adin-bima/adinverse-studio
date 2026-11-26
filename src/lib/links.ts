// Pure link helpers, kept free of markdown-it/highlight.js so the main bundle stays small.
export type LinkTarget = { kind: 'file'; rel: string; anchor?: string } | { kind: 'external'; url: string } | { kind: 'anchor'; id: string };

const SAFE_EXTERNAL = /^(https?:|mailto:)/i;
export const isSafeExternal = (url: string) => SAFE_EXTERNAL.test(url.trim());

function decode(s: string): string {
	try {
		return decodeURIComponent(s);
	} catch {
		return s;
	}
}

export function resolveLink(currentRel: string, href: string): LinkTarget {
	const h = href.trim();
	if (SAFE_EXTERNAL.test(h)) return { kind: 'external', url: h };
	if (h.startsWith('#')) return { kind: 'anchor', id: decode(h.slice(1)) };
	const hash = h.indexOf('#');
	const anchor = hash >= 0 ? decode(h.slice(hash + 1)) : undefined;
	let path = hash >= 0 ? h.slice(0, hash) : h;
	const q = path.indexOf('?');
	if (q >= 0) path = path.slice(0, q);
	path = decode(path);
	const abs = path.startsWith('/');
	const parts = abs ? [] : currentRel.split('/').slice(0, -1);
	for (const seg of path.split('/')) {
		if (seg === '' || seg === '.') continue;
		if (seg === '..') {
			if (parts.length && parts[parts.length - 1] !== '..') parts.pop();
			else parts.push('..');
		} else parts.push(seg);
	}
	const rel = parts.join('/');
	return anchor ? { kind: 'file', rel, anchor } : { kind: 'file', rel };
}

/** GitHub-style heading id. */
export function slug(text: string): string {
	return text
		.trim()
		.toLowerCase()
		.replace(/[^\p{L}\p{N}\s-]/gu, '')
		.replace(/\s/g, '-');
}

export function blockLines(el: Element): [number, number] | null {
	const b = el.closest('[data-line-start]');
	if (!b) return null;
	const a = Number(b.getAttribute('data-line-start'));
	const z = Number(b.getAttribute('data-line-end'));
	return Number.isFinite(a) && Number.isFinite(z) ? [a, z] : null;
}

/** Heading ids are scoped per view so they never collide with app ids or another open copy. */
export const headingId = (scope: string, id: string) => `md-${scope}-${id}`;

/** Anchors of `file.md#h` links, consumed once the target file has rendered. */
export const pendingAnchors = new Map<string, string>();

/** Mounted markdown views by `root\nrel`; one file can be open in both groups. */
const mounted = new Map<string, Map<symbol, { gi: number; scroll: (anchor: string) => void }>>();

export function registerView(key: string, gi: number, scroll: (anchor: string) => void): () => void {
  const id = Symbol();
  let set = mounted.get(key);
  if (!set) mounted.set(key, (set = new Map()));
  set.set(id, { gi, scroll });
  return () => {
    const cur = mounted.get(key);
    cur?.delete(id);
    if (cur && cur.size === 0) mounted.delete(key);
  };
}

/** Scrolls the view in group `gi` (else any mounted one); false when none is mounted. */
export function scrollMounted(key: string, anchor: string, gi: number): boolean {
  const set = mounted.get(key);
  if (!set || set.size === 0) return false;
  const all = [...set.values()];
  (all.find((v) => v.gi === gi) ?? all[0]).scroll(anchor);
  return true;
}

/** Most distinct images one markdown document loads; the rest show their alt text. */
export const MAX_DOC_IMAGES = 20;

/**
 * Groups a document's image targets by file so each is read once. `load` maps a file to the
 * indexes of its <img> elements (first MAX_DOC_IMAGES distinct files); `extra` lists the
 * indexes past the cap; null targets (external) are in neither.
 */
export function imageBatches(targets: (string | null)[], cap = MAX_DOC_IMAGES): { load: Map<string, number[]>; extra: number[] } {
  const load = new Map<string, number[]>();
  const extra: number[] = [];
  targets.forEach((rel, i) => {
    if (rel === null) return;
    const at = load.get(rel);
    if (at) at.push(i);
    else if (load.size < cap) load.set(rel, [i]);
    else extra.push(i);
  });
  return { load, extra };
}
