<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import { viewerZoom } from '../lib/zoom';
	import { Compartment, EditorState } from '@codemirror/state';
	import { EditorView } from '@codemirror/view';
	import { get } from 'svelte/store';
	import { pendingJump } from '../lib/stores';
	import { errorText, fsRead, onFileChanged } from '../lib/api';
	import { coalesced, fileChangeHandler } from '../lib/coalesce';
	import { loadLanguage, readOnlyExtensions, sentChanged, setSelectedLines } from '../lib/cm-setup';
	import { normalizeEol, textChange } from '../lib/text-diff';
	import type { FileContent } from '../lib/types';
	import BinaryInfo from './BinaryInfo.svelte';
	import ImageView from './ImageView.svelte';

	let {
		root,
		rel,
		scroll,
		sent,
		onScroll,
		onSelect
	}: {
		root: string;
		rel: string;
		scroll: number;
		sent: [number, number][];
		onScroll: (top: number) => void;
		onSelect: (range: [number, number] | null) => void;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let view: EditorView | null = null;
	let content = $state<FileContent | null>(null);
	let removed = $state(false);
	let failure = $state('');
	let sentNow: [number, number][] = [];
	const lang = new Compartment();
	let unlisten: (() => void) | null = null;
	let dead = false;
	let req = 0;
	// Sticky: a failure stays visible until some load has succeeded, even if a later reload superseded the first.
	let loadedOnce = false;

	$effect(() => {
		sentNow = sent;
		view?.dispatch({ effects: sentChanged.of(null) });
	});

	/** Scrolls to a line (and picks a line range) asked for by a terminal path, once, when it is for this file. */
	function applyJump() {
		const j = get(pendingJump);
		if (!view || !j || j.root !== root || j.rel !== rel) return;
		pendingJump.set(null);
		const last = view.state.doc.lines;
		const n = Math.min(Math.max(j.line, 1), last);
		const effects = [EditorView.scrollIntoView(view.state.doc.line(n).from, { y: 'start', yMargin: 40 })];
		// `a.ts#L12-L20`: the range is picked as if chosen in the gutter (ready for Alt+K).
		const range: [number, number] | null = j.lineEnd ? [n, Math.min(Math.max(j.lineEnd, n), last)] : null;
		view.dispatch({ effects: range ? [...effects, setSelectedLines.of(range)] : effects });
		if (range) onSelect(range);
	}

	$effect(() => {
		if ($pendingJump) applyJump();
	});

	function ensureView(text: string) {
		if (view || !host) return;
		view = new EditorView({
			parent: host,
			state: EditorState.create({
				doc: normalizeEol(text),
				extensions: [
					readOnlyExtensions({ onGutterSelect: (r) => onSelect(r), sent: () => sentNow, onTextSelect: (r) => {
							onSelect(r);
							// A collapsed selection also drops the gutter highlight (not allowed inside an update).
							if (!r) queueMicrotask(() => view?.dispatch({ effects: setSelectedLines.of(null) }));
						} }),
					lang.of([])
				]
			})
		});
		// The host is `hidden` until content renders; scroll only once it has layout.
		tick().then(() => {
			if (view && !dead) {
				view.scrollDOM.scrollTop = scroll;
				applyJump();
			}
		});
		const name = rel.split('/').pop() ?? rel;
		loadLanguage(name).then((support) => {
			if (!dead && support) view?.dispatch({ effects: lang.reconfigure(support) });
		});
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
			if (c.kind !== 'text') {
				const j = get(pendingJump);
				if (j && j.root === root && j.rel === rel) pendingJump.set(null);
				return;
			}
			if (!view) {
				ensureView(c.text);
				return;
			}
			const cur = view.state.doc.toString();
			const ch = textChange(cur, normalizeEol(c.text));
			if (!ch) return;
			const top = view.scrollDOM.scrollTop;
			// Anchor on the top visible line so edits above it do not make the page jump.
			const pad = view.documentPadding.top;
			const block = view.lineBlockAtHeight(Math.max(0, top - pad));
			const topLine = view.state.doc.lineAt(block.from).number;
			const offset = top - pad - block.top;
			view.dispatch({ changes: ch });
			const doc = view.state.doc;
			const line = doc.line(Math.min(topLine, doc.lines));
			const after = view.lineBlockAt(line.from);
			view.scrollDOM.scrollTop = after.top + pad + offset;
		} catch (e) {
			if (dead) return;
			if (mine !== req) return;
			if (!loadedOnce) failure = errorText(e);
		}
	}

	// Font size follows `--viewer-zoom` (CSS); CodeMirror re-measures once per change.
	$effect(() => {
		void $viewerZoom;
		untrack(() => tick().then(() => view?.requestMeasure()));
	});
	// One load in flight at most; changes that arrive meanwhile make one more.
	const reload = coalesced(load);

	onMount(async () => {
		try {
			const un = await onFileChanged(
				fileChangeHandler(root, rel, {
					removed: () => {
						// Invalidate in-flight reads so they cannot clear the removed notice.
						req++;
						removed = true;
					},
					changed: () => void reload()
				})
			);
			if (dead) un();
			else unlisten = un;
		} catch {
			// Live reload is unavailable, the initial load must still run.
		}
		await reload();
	});

	/** Text of the editor selection, '' when none. */
	export function selectedText(): string {
		if (!view) return '';
		const { from, to } = view.state.selection.main;
		return from === to ? '' : view.state.sliceDoc(from, to);
	}

	export function selectAll(): void {
		if (!view) return;
		view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } });
		view.focus();
	}

	/** Viewport point under the first line of `line`, or null while it is not laid out. */
	export function pointAtLine(line: number): { x: number; y: number } | null {
		if (!view) return null;
		const n = Math.min(Math.max(line, 1), view.state.doc.lines);
		const c = view.coordsAtPos(view.state.doc.line(n).from);
		return c ? { x: c.left, y: c.bottom + 6 } : null;
	}

	onDestroy(() => {
		dead = true;
		unlisten?.();
		if (view) onScroll(view.scrollDOM.scrollTop);
		view?.destroy();
		view = null;
		content = null;
	});

	// The editor needs its host to exist before the first text arrives.
	$effect(() => {
		if (host && content?.kind === 'text') ensureView(content.text);
	});
</script>

<div class="code">
	{#if failure}
		<p class="banner err" role="alert">{failure}</p>
	{/if}
	{#if removed}
		<p class="banner warn" role="status">File dihapus dari disk</p>
	{/if}
	{#if content?.kind === 'text' && content.truncated}
		<p class="banner warn" role="status">File lebih dari 5 MB, hanya 5 MB pertama yang ditampilkan</p>
	{/if}
	{#if content?.kind === 'image'}
		<ImageView dataUrl={content.dataUrl} name={rel.split('/').pop() ?? rel} mime={content.mime} size={content.size} />
	{:else if content?.kind === 'binary'}
		<BinaryInfo {root} {rel} size={content.size} reason={content.reason} />
	{/if}
	<div class="cm" bind:this={host} hidden={content?.kind !== 'text'}></div>
</div>

<style>
	.code {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}
	.cm {
		flex: 1;
		min-height: 0;
		contain: strict;
	}
	.cm[hidden] {
		display: none;
	}
	.cm :global(.cm-editor) {
		height: 100%;
	}
	.banner {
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
</style>
