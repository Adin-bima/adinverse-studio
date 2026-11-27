<script lang="ts" module>
	let scopeSeq = 0;
</script>

<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { AtIcon } from '@hugeicons/core-free-icons';
	import { errorText, fsMeta, fsRead, onFileChanged, openExternal } from '../lib/api';
	import { diagrams, runDiagrams } from '../lib/diagrams';
	import { docImages } from '../lib/image-cache';
	import { blockLines, headingId, imageBatches, pendingAnchors, registerView, resolveLink, scrollMounted, slug } from '../lib/links';
	import { blockAt, contentHeight, firstEndingBelow, firstLineOffset, lastAtMost, MENTION_SIZE } from '../lib/block-search';
	import { coalesced, fileChangeHandler } from '../lib/coalesce';
	import type { FileContent } from '../lib/types';
	import CodeView from './CodeView.svelte';

	let {
		root,
		rel,
		gi,
		mode,
		scroll,
		sent,
		onMode,
		onScroll,
		onSelect,
		onOpenFile,
		onMention
	}: {
		root: string;
		rel: string;
		gi: number;
		mode: 'render' | 'source' | 'code' | 'image' | 'binary';
		scroll: number;
		sent: [number, number][];
		onMode: (m: 'render' | 'source') => void;
		onScroll: (top: number) => void;
		onSelect: (range: [number, number] | null) => void;
		onOpenFile: (rel: string) => void;
		onMention: (range: [number, number]) => void;
	} = $props();

	const source = $derived(mode === 'source');
	const scope = `${++scopeSeq}`;
	const key = `${root}\n${rel}`;

	let box: HTMLDivElement | undefined = $state();
	let codeView = $state<ReturnType<typeof CodeView> | null>(null);
	let content = $state<FileContent | null>(null);
	let article: HTMLElement | undefined = $state();
	// Blocks on the page (null after a mount that could not pair blocks with elements).
	let placed: import('../lib/md-dom').Placed[] | null = null;
	let shown: import('../lib/markdown').Doc | null = null;
	let removed = $state(false);
	let failure = $state('');
	let hover = $state<{ top: number; range: [number, number] } | null>(null);
	let unlisten: (() => void) | null = null;
	let unregister: (() => void) | null = null;
	let dead = false;
	let req = 0;
	let post = 0;
	let loadedOnce = false;
	let lastText: string | null = null;

	const lineOf = (el: Element) => Number(el.getAttribute('data-line-start'));

	/** The first block still visible at the top, and how far it is scrolled past. */
	function topAnchor(): { el: Element; line: number; offset: number } | null {
		if (!box || !article) return null;
		const top = box.getBoundingClientRect().top;
		const kids = article.children;
		// Top-level blocks are in page order: binary search instead of measuring them all.
		const i = firstEndingBelow(kids.length, (k) => kids[k].getBoundingClientRect().bottom, top);
		const el = kids[i];
		if (!el?.hasAttribute('data-line-start')) return null;
		return { el, line: lineOf(el), offset: top - el.getBoundingClientRect().top };
	}

	/** Puts the anchor block back at the top: the same element when it was kept, else by line. */
	function restoreAnchor(a: { el: Element; line: number; offset: number }) {
		if (!box || !article) return;
		let target: Element | null = a.el.isConnected && box.contains(a.el) ? a.el : null;
		if (!target) {
			const kids = article.children;
			target = kids[lastAtMost(kids.length, (k) => lineOf(kids[k]), a.line)] ?? null;
			for (const el of target?.querySelectorAll('[data-line-start]') ?? []) {
				if (lineOf(el) > a.line) break;
				target = el;
			}
		}
		if (!target) return;
		box.scrollTop += target.getBoundingClientRect().top - box.getBoundingClientRect().top + a.offset;
	}

	async function load() {
		const mine = ++req;
		try {
			const c = await fsRead(root, rel);
			if (dead || mine !== req) return;
			loadedOnce = true;
			removed = false;
			failure = '';
			content = c;
			if (c.kind !== 'text') return;
			// A change event for the same bytes (touch, editor save without edits) costs nothing.
			if (c.text === lastText) return;
			let md: typeof import('../lib/markdown');
			let dom: typeof import('../lib/md-dom');
			try {
				[md, dom] = await Promise.all([import('../lib/markdown'), import('../lib/md-dom')]);
			} catch (e) {
				if (!dead && mine === req) failure = errorText(e);
				return;
			}
			if (dead || mine !== req || !article) return;
			const doc = md.docBlocks(key, c.text);
			lastText = c.text;
			if (doc === shown) return;
			// Everything is laid out for the measuring below, so restore and anchors see real heights.
			const anchor = loadedOnceRendered ? topAnchor() : null;
			article.classList.remove('cv');
			// Unchanged blocks keep their elements; only changed ones are created. Changed link
			// references can change any block, so they replace the whole page.
			placed = placed && shown && shown.refs === doc.refs ? dom.patchBlocks(article, placed, doc.blocks) : dom.mountBlocks(article, doc.blocks);
			shown = doc;
			await tick();
			if (dead || mine !== req || !box) return;
			if (anchor) restoreAnchor(anchor);
			else if (!loadedOnceRendered) box.scrollTop = scroll;
			loadedOnceRendered = true;
			settle(article);
			void enhance(box);
			const want = pendingAnchors.get(key);
			if (want !== undefined) {
				pendingAnchors.delete(key);
				scrollToAnchor(want);
			}
		} catch (e) {
			if (dead || mine !== req) return;
			if (!loadedOnce) failure = errorText(e);
		}
	}
	let loadedOnceRendered = false;
	let renderTop = 0;
	let wasSource = false;
	// One load in flight at most; changes that arrive meanwhile make one more.
	const reload = coalesced(load);
	// A change seen while the source is shown; rendered when the view is toggled back.
	let stale = false;

	function request() {
		if (source) stale = true;
		else void reload();
	}

	let mermaidReady: Promise<typeof import('mermaid').default> | null = null;
	function mermaidLib() {
		return (mermaidReady ??= import('mermaid').then(({ default: m }) => {
			m.initialize({ startOnLoad: false, securityLevel: 'strict', theme: 'dark' });
			return m;
		}));
	}

	/**
	 * Lets the engine skip layout and paint of blocks far from the viewport. Each new block first
	 * records its measured height as its placeholder size, so nothing shifts when it is skipped.
	 */
	function settle(el: HTMLElement) {
		const kids = [...el.children] as HTMLElement[];
		// Everything laid out (no skipped blocks) and contained like the final state, so the
		// measured heights match; every block is measured again (zoom or width may have changed).
		el.classList.remove('cv');
		el.classList.add('cv-measure');
		const heights = kids.map((k) => {
			const h = k.getBoundingClientRect().height;
			return h > 0 ? contentHeight(h, getComputedStyle(k)) : 0;
		});
		kids.forEach((k, i) => {
			if (heights[i] > 0) k.style.containIntrinsicSize = `auto ${Math.round(heights[i])}px`;
		});
		el.classList.remove('cv-measure');
		el.classList.add('cv');
	}

	/** Post-render passes: heading ids, images through the backend, mermaid diagrams. */
	async function enhance(el: HTMLElement) {
		const mine = ++post;
		const used = new Map<string, number>();
		for (const h of el.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6')) {
			const base = slug(h.textContent ?? '');
			const n = used.get(base) ?? 0;
			used.set(base, n + 1);
			h.id = headingId(scope, n ? `${base}-${n}` : base);
		}
		const off = (img: HTMLImageElement, text: string) =>
			img.replaceWith(Object.assign(document.createElement('span'), { className: 'img-off', textContent: text }));
		const imgs = [...el.querySelectorAll<HTMLImageElement>('img[data-src]')];
		const targets = imgs.map((img) => {
			const t = resolveLink(rel, img.dataset.src ?? '');
			return t.kind === 'file' ? t.rel : null;
		});
		const { load: batches, extra } = imageBatches(targets);
		imgs.forEach((img, i) => targets[i] === null && off(img, img.alt || 'Gambar eksternal tidak dimuat'));
		for (const i of extra) off(imgs[i], imgs[i].alt || targets[i]!);
		const show = (img: HTMLImageElement, url: string) => {
			if (img.getAttribute('src') !== url) img.src = url;
		};
		// Known images show at once (no blank while re-rendering); the cache then checks them.
		for (const [file, at] of batches) {
			const url = docImages.peek(root, file);
			if (url) for (const i of at) show(imgs[i], url);
		}
		if (batches.size) {
			void docImages.load(root, [...batches.keys()], { meta: fsMeta, read: fsRead }, (file, url) => {
				if (post !== mine || dead) return;
				for (const i of batches.get(file) ?? []) {
					if (url) show(imgs[i], url);
					else if (imgs[i].isConnected) off(imgs[i], imgs[i].alt || file);
				}
			});
		}
		// Diagrams kept from the previous render are skipped; known sources reuse their SVG.
		const nodes = [...el.querySelectorAll<HTMLElement>('div.mermaid[data-src]:not([data-diagram])')];
		if (!nodes.length) return;
		try {
			const mermaid = await mermaidLib();
			await runDiagrams(
				nodes,
				{
					run: (n) => mermaid.run({ nodes: [n] }),
					live: () => post === mine && !dead,
					idInUse: (id) => document.getElementById(id) !== null
				},
				diagrams
			);
		} catch {
			for (const n of nodes) {
				n.classList.add('mermaid-err');
				n.textContent = 'Diagram tidak dapat dimuat';
			}
		}
	}

	function scrollToAnchor(id: string) {
		box?.querySelector(`[id="${CSS.escape(headingId(scope, id))}"]`)?.scrollIntoView();
	}

	// Switching to Sumber hides the render box, which drops its scroll offset.
	$effect(() => {
		const src = source;
		if (src && !wasSource && box) renderTop = box.scrollTop;
		if (!src && wasSource) {
			void tick().then(() => {
				if (box && !dead) box.scrollTop = renderTop;
				if (stale && !dead) {
					stale = false;
					void reload();
				}
			});
		}
		wasSource = src;
	});

	function click(e: MouseEvent) {
		if (e.button !== 0 && e.button !== 1) return;
		const a = (e.target as Element).closest('a');
		if (!a || !box?.contains(a)) return;
		e.preventDefault();
		const href = a.getAttribute('href');
		if (!href) return;
		const t = resolveLink(rel, href);
		if (t.kind === 'external') void openExternal(t.url);
		else if (t.kind === 'file') {
			if (t.rel === rel) {
				if (t.anchor) scrollToAnchor(t.anchor);
			} else {
				const tk = `${root}\n${t.rel}`;
				if (t.anchor && scrollMounted(tk, t.anchor, gi)) {
					// already open: scrolled directly
				} else if (t.anchor && /\.(md|markdown)$/i.test(t.rel)) pendingAnchors.set(tk, t.anchor);
				onOpenFile(t.rel);
			}
		} else scrollToAnchor(t.id);
	}

	export function pointAtLine(line: number) {
		return codeView?.pointAtLine(line) ?? null;
	}

	export function selectAll(): void {
		codeView?.selectAll();
	}

	/** Selected text: rendered selection, or the source editor's. */
	export function selectedText(): string {
		const code = codeView?.selectedText() ?? '';
		if (code) return code;
		const sel = window.getSelection();
		return box && sel && !sel.isCollapsed && sel.anchorNode && box.contains(sel.anchorNode) ? sel.toString() : '';
	}

	/** Lines covered by the text selection inside the rendered document, or null. */
	export function selectionLines(): [number, number] | null {
		const sel = window.getSelection();
		if (!box || !sel || sel.isCollapsed || !sel.anchorNode || !sel.focusNode) return null;
		const of = (n: Node) => {
			const el = n instanceof Element ? n : n.parentElement;
			return el && box!.contains(el) ? blockLines(el) : null;
		};
		const a = of(sel.anchorNode);
		const b = of(sel.focusNode);
		if (!a || !b) return a ?? b;
		return [Math.min(a[0], b[0]), Math.max(a[1], b[1])];
	}

	/** The innermost rendered block under a pointer position, or null. */
	function blockEl(t: Element, clientY: number): Element | null {
		if (!box) return null;
		let el = t.closest('[data-line-start]');
		if (!el || !box.contains(el)) {
			// Over the padding next to a block: find the top-level block at this height by binary
			// search, then the innermost block inside it.
			el = null;
			const kids = article?.children;
			const i = kids ? blockAt(kids.length, (k) => kids[k].getBoundingClientRect(), clientY) : -1;
			if (kids && i >= 0) {
				el = kids[i];
				for (const b of el.querySelectorAll('[data-line-start]')) {
					const r = b.getBoundingClientRect();
					if (clientY >= r.top && clientY < r.bottom) el = b;
					else if (r.top > clientY) break;
				}
			}
		}
		return el;
	}

	/** Source lines of the block under a right-click target, or null. */
	export function blockLinesAt(t: Element, clientY: number): [number, number] | null {
		const el = blockEl(t, clientY);
		return el && blockLines(el);
	}

	function move(e: MouseEvent) {
		const t = e.target as Element;
		if (t.closest('.mention')) return;
		if (!box) return;
		const el = blockEl(t, e.clientY);
		const r = el && blockLines(el);
		if (!r || !el) return (hover = null);
		// Centred on the block's first line (headings, code blocks and paragraphs differ).
		const top = el.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop + firstLineOffset(getComputedStyle(el));
		hover = { top, range: r };
	}

	onMount(async () => {
		unregister = registerView(key, gi, scrollToAnchor);
		try {
			const un = await onFileChanged(
				fileChangeHandler(root, rel, {
					removed: () => {
						req++;
						removed = true;
					},
					changed: request
				})
			);
			if (dead) un();
			else unlisten = un;
		} catch {
			// Live reload is unavailable, the initial load must still run.
		}
		request();
	});

	onDestroy(() => {
		dead = true;
		unregister?.();
		unlisten?.();
		if (box && !source) onScroll(box.scrollTop);
	});
</script>

<div class="md">
	<div class="modes" role="group" aria-label="Mode tampilan">
		<button class:on={!source} aria-pressed={!source} onclick={() => onMode('render')}>Render</button>
		<button class:on={source} aria-pressed={source} onclick={() => onMode('source')}>Sumber</button>
	</div>
	{#if source}
		<CodeView bind:this={codeView} {root} {rel} {scroll} {sent} {onScroll} {onSelect} />
	{/if}
	<!-- Kept mounted while the source is shown so scroll and diagrams survive the toggle. -->
	<div class="render" hidden={source}>
		{#if failure}
			<p class="banner err" role="alert">{failure}</p>
		{/if}
		{#if removed}
			<p class="banner warn" role="status">File dihapus dari disk</p>
		{/if}
		{#if content?.kind === 'text' && content.truncated}
			<p class="banner warn" role="status">File lebih dari 5 MB, hanya 5 MB pertama yang ditampilkan</p>
		{/if}
		{#if content && content.kind !== 'text'}
			<p class="note">Tampilan untuk jenis file ini belum tersedia.</p>
		{/if}
		<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
		<div class="scroller" bind:this={box} onclick={click} onauxclick={click} onmousemove={move} onmouseleave={() => (hover = null)} hidden={content?.kind !== 'text'}>
			<article class="doc" bind:this={article}></article>
			{#if hover}
				<button
					class="mention icon-btn"
					style:top="{hover.top}px"
					style:width="{MENTION_SIZE}px"
					style:height="{MENTION_SIZE}px"
					title="Mention"
					aria-label="Mention baris {hover.range[0]}–{hover.range[1]}"
					onclick={() => hover && onMention(hover.range)}
				>
					<HugeiconsIcon icon={AtIcon} size={14} strokeWidth={1.8} />
				</button>
			{/if}
		</div>
	</div>
</div>

<style>
	.md {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}
	.modes {
		display: flex;
		gap: 2px;
		padding: 4px 8px;
		border-bottom: 1px solid var(--line);
		flex-shrink: 0;
	}
	.modes button {
		padding: 2px 10px;
		border: 0;
		border-radius: 5px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.modes button.on {
		background: var(--tab-active);
		color: var(--text);
	}
	.render {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}
	.render[hidden] {
		display: none;
	}
	.scroller {
		position: relative;
		flex: 1;
		min-height: 0;
		overflow: auto;
		overscroll-behavior: contain;
		scroll-behavior: auto;
	}
	.scroller[hidden] {
		display: none;
	}
	.doc {
		max-width: 860px;
		padding: 16px 24px 48px 36px;
		line-height: 1.6;
		overflow-wrap: anywhere;
		font-size: calc(13px * var(--viewer-zoom, 1));
	}
	/* Same containment as `cv` without skipping, for measuring the placeholder sizes. */
	.doc.cv-measure > :global(:not(.mermaid, :has(img, .mermaid, table))) {
		contain: layout style;
	}
	/* Blocks off screen skip layout and paint; diagrams, images and tables (which may be wider than the block) keep their layout. */
	.doc.cv > :global(:not(.mermaid, :has(img, .mermaid, table))) {
		content-visibility: auto;
		contain-intrinsic-size: auto 300px;
	}
	.mention {
		position: absolute;
		left: 8px;
		display: grid;
		place-items: center;
		box-sizing: border-box;
		padding: 0;
		line-height: 0;
		border: 1px solid var(--line);
		border-radius: 5px;
		background: var(--chrome);
		color: var(--dim);
		cursor: pointer;
	}
	.mention:hover {
		color: var(--text);
	}
	.banner,
	.note {
		margin: 0;
		padding: 6px 12px;
		font-size: 12px;
		flex-shrink: 0;
	}
	.banner.warn {
		background: rgba(224, 176, 74, 0.14);
		color: var(--warn);
	}
	.banner.err {
		background: rgba(224, 96, 96, 0.14);
		color: #e08080;
	}
	.note {
		color: var(--dim);
		padding: 12px;
	}
	.doc :global(a) {
		color: var(--working);
	}
	.doc :global(h1),
	.doc :global(h2) {
		border-bottom: 1px solid var(--line);
		padding-bottom: 0.25em;
	}
	.doc :global(pre),
	.doc :global(table),
	.doc :global(img) {
		contain: content;
	}
	.doc :global(pre) {
		padding: 10px 12px;
		overflow: auto;
		background: var(--chrome);
		border-radius: 6px;
		font-family: var(--mono);
		font-size: calc(12.5px * var(--viewer-zoom, 1));
	}
	.doc :global(code) {
		font-family: var(--mono);
		font-size: 0.9em;
	}
	.doc :global(:not(pre) > code) {
		padding: 1px 5px;
		background: var(--chrome);
		border-radius: 4px;
	}
	.doc :global(blockquote) {
		margin: 0;
		padding: 0 14px;
		border-left: 3px solid var(--line);
		color: var(--dim);
	}
	.doc :global(table) {
		border-collapse: collapse;
	}
	.doc :global(th),
	.doc :global(td) {
		padding: 4px 10px;
		border: 1px solid var(--line);
	}
	.doc :global(img) {
		max-width: 100%;
	}
	.doc :global(.contains-task-list) {
		list-style: none;
		padding-left: 4px;
	}
	.doc :global(.mermaid) {
		margin: 12px 0;
		text-align: center;
	}
	.doc :global(.mermaid[data-src]:not([data-processed])) {
		white-space: pre;
		font-family: var(--mono);
		font-size: 12px;
		color: var(--dim);
		text-align: left;
	}
	.doc :global(.mermaid-err),
	.doc :global(.img-off) {
		color: var(--warn);
		font-size: 12px;
	}
	.doc :global(.hljs-comment),
	.doc :global(.hljs-quote) {
		color: #7f8c85;
	}
	.doc :global(.hljs-keyword),
	.doc :global(.hljs-selector-tag),
	.doc :global(.hljs-literal) {
		color: #c792ea;
	}
	.doc :global(.hljs-string),
	.doc :global(.hljs-attr),
	.doc :global(.hljs-addition) {
		color: #a5d6a7;
	}
	.doc :global(.hljs-number),
	.doc :global(.hljs-built_in),
	.doc :global(.hljs-type) {
		color: #e0b04a;
	}
	.doc :global(.hljs-title),
	.doc :global(.hljs-section),
	.doc :global(.hljs-name) {
		color: #6aa8f0;
	}
	.doc :global(.hljs-deletion) {
		color: #e08080;
	}
</style>
