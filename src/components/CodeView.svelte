<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import { viewerZoom } from '../lib/zoom';
	import { Compartment, EditorState, Text } from '@codemirror/state';
	import { EditorView } from '@codemirror/view';
	import { get } from 'svelte/store';
	import { pendingJump, prefs } from '../lib/stores';
	import { errorText, fsRead, fsWrite, onFileChanged, prettierAvailable, prettierFormat } from '../lib/api';
	import { editKey, edits, endEdit, markDirty, stashDraft, takeDraft } from '../lib/edit-session';
	import { toast } from '../lib/toast';
	import { coalesced, fileChangeHandler } from '../lib/coalesce';
	import { loadLanguage, modeExtensions, sentChanged, setSelectedLines, viewerExtensions } from '../lib/cm-setup';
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
		onSelect,
		onEditInfo
	}: {
		root: string;
		rel: string;
		scroll: number;
		sent: [number, number][];
		onScroll: (top: number) => void;
		onSelect: (range: [number, number] | null) => void;
		/** Whether this file can be edited (whole text) and has a project Prettier. */
		onEditInfo?: (info: { editable: boolean; prettier: boolean }) => void;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let view: EditorView | null = null;
	let content = $state<FileContent | null>(null);
	let removed = $state(false);
	let failure = $state('');
	let sentNow: [number, number][] = [];
	const lang = new Compartment();
	const mode = new Compartment();
	const key = untrack(() => editKey(root, rel));
	/** Editing while this file is in `edits`; the pane's Edit button puts it there. */
	const editing = $derived(!!$edits[key]);
	/** Disk text (LF) the edit is based on: what a save expects to replace. */
	let base = '';
	let baseDoc = Text.empty;
	let dirty = false;
	/** Disk text (LF) that changed under unsaved edits; the banner asks what to do. */
	let conflict = $state<string | null>(null);
	let busy = $state(false);
	let hasPrettier = $state(false);
	$effect(() => {
		const editable = content?.kind === 'text' && !content.truncated;
		onEditInfo?.({ editable, prettier: editable && hasPrettier });
	});
	/** A view restored from a draft: the first load only checks the disk against its base. */
	let restored = untrack(() => takeDraft(key));

	function setBase(text: string) {
		base = text;
		baseDoc = Text.of(text.split('\n'));
		syncDirty();
	}

	function syncDirty() {
		const d = !!view && !view.state.doc.eq(baseDoc);
		if (d === dirty) return;
		dirty = d;
		markDirty(key, d);
	}

	const editOpts = { onSave: () => void save(), onFormat: () => void format() };

	$effect(() => {
		const on = editing;
		untrack(() => {
			if (!view) return;
			view.dispatch({ effects: mode.reconfigure(modeExtensions(on ? editOpts : null)) });
			if (on) {
				checkEditable();
				view.focus();
			} else if (dirty || conflict !== null) {
				// Leaving edit mode drops unsaved changes (the pane confirms first).
				conflict = null;
				replaceDoc(base);
			}
		});
	});

	/** Truncated files cannot be saved whole, so they never enter edit mode. */
	function checkEditable() {
		if (content?.kind === 'text' && content.truncated) {
			toast('File lebih dari 5 MB tidak bisa diedit');
			endEdit(key);
			return;
		}
		checkPrettier();
	}

	function checkPrettier() {
		void prettierAvailable(root, rel).then(
			(v) => !dead && (hasPrettier = v),
			() => !dead && (hasPrettier = false)
		);
	}

	function replaceDoc(text: string) {
		if (!view) return;
		const ch = textChange(view.state.doc.toString(), text);
		if (ch) view.dispatch({ changes: ch });
		syncDirty();
	}

	/** Formats the editor text with the project's Prettier; false when it failed. */
	export async function format(): Promise<boolean> {
		if (!view || !editing || busy) return false;
		const before = view.state.doc.toString();
		busy = true;
		try {
			const out = normalizeEol(await prettierFormat(root, rel, before));
			if (dead || !view) return false;
			// Typing during the run wins over the formatted text.
			if (view.state.doc.toString() !== before) return false;
			replaceDoc(out);
			return true;
		} catch (e) {
			if (!dead) toast(`Format gagal: ${errorText(e)}`);
			return false;
		} finally {
			busy = false;
		}
	}

	export async function save(force = false): Promise<void> {
		if (!view || !editing || busy) return;
		if ($prefs.formatOnSave && hasPrettier) await format();
		if (!view || dead || busy) return;
		const text = view.state.doc.toString();
		busy = true;
		try {
			const r = await fsWrite(root, rel, text, base, force);
			if (dead) return;
			if (r.kind === 'conflict') {
				conflict = normalizeEol(r.disk);
				return;
			}
			conflict = null;
			setBase(text);
			toast('Tersimpan');
		} catch (e) {
			if (!dead) toast(`Gagal menyimpan: ${errorText(e)}`);
		} finally {
			busy = false;
		}
	}

	export function canFormat(): boolean {
		return hasPrettier;
	}

	function takeDisk() {
		if (conflict === null) return;
		const disk = conflict;
		conflict = null;
		setBase(disk);
		replaceDoc(disk);
	}

	function keepMine() {
		if (conflict === null) return;
		const disk = conflict;
		conflict = null;
		setBase(disk);
		void save();
	}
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
				doc: restored ? restored.text : normalizeEol(text),
				extensions: [
					viewerExtensions({ onGutterSelect: (r) => onSelect(r), sent: () => sentNow, onTextSelect: (r) => {
							onSelect(r);
							// A collapsed selection also drops the gutter highlight (not allowed inside an update).
							if (!r) queueMicrotask(() => view?.dispatch({ effects: setSelectedLines.of(null) }));
						} }),
					lang.of([]),
					mode.of(modeExtensions(editing ? editOpts : null)),
					EditorView.updateListener.of((u) => {
						if (u.docChanged) syncDirty();
					})
				]
			})
		});
		const disk = normalizeEol(text);
		setBase(restored ? restored.base : disk);
		// A restored draft whose file moved on meanwhile: ask before anything is overwritten.
		if (restored && disk !== restored.base) conflict = disk;
		restored = null;
		if (editing) checkEditable();
		else checkPrettier();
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
			const disk = normalizeEol(c.text);
			if (dirty) {
				// Unsaved edits: never overwrite them; ask when the disk moved away from their base.
				if (disk !== base) conflict = disk;
				return;
			}
			if (disk === base && conflict === null) return;
			conflict = null;
			setBase(disk);
			const cur = view.state.doc.toString();
			const ch = textChange(cur, disk);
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
			syncDirty();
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
		if (view && editing && dirty) stashDraft(key, { base, text: view.state.doc.toString() });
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
	{#if conflict !== null}
		<div class="banner warn conflict" role="alert">
			<span>File berubah di disk sejak mulai diedit.</span>
			<button onclick={takeDisk}>Pakai versi disk</button>
			<button onclick={keepMine}>Timpa dengan editanku</button>
		</div>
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
	.conflict {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.conflict span {
		flex: 1;
	}
	.conflict button {
		height: 22px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 5px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.banner.err {
		background: rgba(224, 96, 96, 0.14);
		color: #e08080;
	}
</style>
