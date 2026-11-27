import { Lru } from './lru';

/**
 * Rendered mermaid SVGs by diagram source. Kept as detached DOM clones, never as markup
 * strings, so a cached diagram is never parsed again as HTML.
 */
export class DiagramCache {
	private lru: Lru<string, { svg: Element; id: string; weight: number }>;

	constructor(maxEntries: number, maxChars: number) {
		this.lru = new Lru({ maxEntries, maxWeight: maxChars, weigh: (_k, v) => v.weight });
	}

	get size() {
		return this.lru.size;
	}

	get(src: string) {
		return this.lru.get(src);
	}

	set(src: string, svg: Element, weight: number) {
		this.lru.set(src, { svg: svg.cloneNode(true) as Element, id: svg.id, weight });
	}
}

/** Shared by all markdown views: 50 diagrams or ~1M characters of SVG markup (weighed 4x). */
export const diagrams = new DiagramCache(50, 4_000_000);

/**
 * Renders the mermaid nodes that are not done yet, one at a time. A source seen before reuses
 * its SVG unless that SVG's id is already in the document (ids must stay unique).
 */
export async function runDiagrams(
	nodes: HTMLElement[],
	deps: { run: (n: HTMLElement) => Promise<void>; live: () => boolean; idInUse: (id: string) => boolean },
	cache: DiagramCache
): Promise<void> {
	for (const n of nodes) {
		if (!deps.live()) return;
		if (n.dataset.diagram) continue;
		const src = n.dataset.src ?? '';
		const hit = cache.get(src);
		if (hit && hit.id && !deps.idInUse(hit.id)) {
			n.replaceChildren(hit.svg.cloneNode(true));
			n.setAttribute('data-processed', 'true');
			n.dataset.diagram = 'done';
			continue;
		}
		n.textContent = src;
		// Claimed: a newer pass started while this one runs leaves the node alone.
		n.dataset.diagram = 'running';
		try {
			await deps.run(n);
			const svg = n.firstElementChild;
			// Weight estimate: a live SVG tree costs several times its markup; count 4x the length.
			if (svg) cache.set(src, svg, n.innerHTML.length * 4);
		} catch (e) {
			n.classList.add('mermaid-err');
			n.textContent = `Diagram tidak valid: ${e instanceof Error ? e.message : String(e)}`;
		}
		n.dataset.diagram = 'done';
	}
}
