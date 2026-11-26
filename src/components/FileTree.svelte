<script lang="ts" module>
	/** Expanded folders per root, kept for the app session (not persisted). */
	const expandedByRoot = new Map<string, Set<string>>();
</script>

<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		ArrowDown01Icon,
		ArrowRight01Icon,
		File01Icon,
		Folder01Icon,
		FolderOpenIcon
	} from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { onDirChange } from '../lib/explorer';
	import { isMentionKey } from '../lib/mention';
	import { mentionDraft } from '../lib/send';
	import { dirMarks, markOf, newerToken, visibleRows, type TreeNode } from '../lib/tree-state';
	import type { FsEntry, GitMark } from '../lib/types';

	let {
		root,
		showIgnored,
		watchFiles = [],
		onOpen
	}: {
		root: string;
		showIgnored: boolean;
		/** Open viewer files under this root; watched together with the open folders. */
		watchFiles?: string[];
		onOpen: (rel: string) => void;
	} = $props();

	const ROW = 22;
	const MARK_TEXT: Record<GitMark, string> = {
		M: 'diubah',
		A: 'ditambahkan',
		U: 'belum dilacak',
		D: 'dihapus',
		R: 'dipindah',
		C: 'konflik'
	};

	// Folder listings by rel ('' = root). Replaced, never mutated.
	let children = $state.raw<Record<string, FsEntry[]>>({});
	let expanded = $state.raw<Set<string>>(new Set());
	let marks = $state.raw<Record<string, GitMark>>({});
	let error = $state('');
	let loading = $state(true);
	// Focused row by path, so reloads and expand/collapse above it keep it in place.
	let focusRel = $state<string | null>(null);
	// Last valid index: where focus lands when its row disappears.
	let lastIdx = 0;
	let scrollTop = $state(0);
	let height = $state(0);
	let scrollEl: HTMLDivElement | undefined = $state();
	// Bumped on root or filter change; late replies for an older one are dropped.
	let gen = 0;

	function build(rel: string): TreeNode[] {
		return (children[rel] ?? []).map((e) =>
			e.isDir && expanded.has(e.rel) && children[e.rel] ? { ...e, children: build(e.rel) } : e
		);
	}

	const dm = $derived(dirMarks(marks));
	const rows = $derived(
		visibleRows({ name: '', rel: '', isDir: true, ignored: false, hidden: false, children: build('') }, expanded)
	);
	const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 5));
	const last = $derived(Math.min(rows.length, Math.ceil((scrollTop + height) / ROW) + 5));
	const slice = $derived(rows.slice(first, last));
	const focusIdx = $derived.by(() => {
		if (rows.length === 0) return -1;
		const i = focusRel === null ? -1 : rows.findIndex((r) => r.rel === focusRel);
		return i >= 0 ? i : Math.min(lastIdx, rows.length - 1);
	});
	// Row gone (deleted, parent collapsed, filter): adopt the nearest valid row.
	$effect(() => {
		if (focusIdx < 0) return;
		lastIdx = focusIdx;
		const rel = rows[focusIdx].rel;
		if (rel !== focusRel) focusRel = rel;
	});
	const idBase = `tree-${Math.random().toString(36).slice(2, 8)}`;

	async function load(rel: string, g = gen) {
		try {
			const list = await api.fsListDir(root, rel, showIgnored);
			if (g !== gen) return;
			children = { ...children, [rel]: list };
			if (rel === '') error = '';
		} catch (e) {
			if (g !== gen) return;
			if (rel === '') error = api.errorText(e);
			else {
				// Folder gone or unreadable: show it collapsed.
				const { [rel]: _gone, ...rest } = children;
				children = rest;
				setExpanded(new Set([...expanded].filter((d) => d !== rel && !d.startsWith(rel + '/'))));
			}
		} finally {
			if (rel === '' && g === gen) loading = false;
		}
	}

	async function loadGit(g = gen) {
		try {
			const m = await api.fsGitStatus(root);
			if (g === gen) marks = m;
		} catch {
			if (g === gen) marks = {};
		}
	}

	let gitTimer: ReturnType<typeof setTimeout> | undefined;
	function gitSoon() {
		clearTimeout(gitTimer);
		gitTimer = setTimeout(() => loadGit(), 300);
	}

	function setExpanded(next: Set<string>) {
		expanded = next;
		expandedByRoot.set(root, next);
	}

	export function reload() {
		const g = ++gen;
		const r = root;
		loading = true;
		children = {};
		error = '';
		expanded = expandedByRoot.get(r) ?? new Set();
		load('', g);
		for (const d of expanded) load(d, g);
		loadGit(g);
	}

	// New root (space switch) or ignored filter: fresh tree, expand state per root.
	$effect(() => {
		void root;
		void showIgnored;
		untrack(() => {
			focusRel = null;
			lastIdx = 0;
			scrollTop = 0;
			if (scrollEl) scrollEl.scrollTop = 0;
			reload();
		});
	});

	let watchGen: number | null = null;
	let destroyed = false;

	// Watch the root and every opened, loaded folder. Keyed by string so reloads don't re-send.
	const watchKey = $derived(
		JSON.stringify([root, watchFiles, ['', ...[...expanded].filter((d) => children[d])].sort()])
	);
	$effect(() => {
		const [r, files, dirs] = JSON.parse(watchKey) as [string, string[], string[]];
		const t = setTimeout(() => {
			api.fsWatchSet(r, files, dirs).then(
				(w) => {
					watchGen = newerToken(watchGen, w.token);
					// Unmounted while the set was in flight: undo it.
					if (destroyed) api.fsWatchClear(w.token).catch(() => {});
				},
				(e) => console.error('fs_watch_set', e)
			);
		}, 50);
		return () => clearTimeout(t);
	});

	onMount(() =>
		onDirChange((e) => {
			if (e.root !== root) return;
			if (e.rel in children) load(e.rel);
			gitSoon();
		})
	);

	onDestroy(() => {
		clearTimeout(gitTimer);
		destroyed = true;
		if (watchGen !== null) api.fsWatchClear(watchGen).catch(() => {});
	});

	function toggle(rel: string) {
		const next = new Set(expanded);
		if (next.has(rel)) next.delete(rel);
		else {
			next.add(rel);
			if (!children[rel]) load(rel);
		}
		setExpanded(next);
	}

	function activateRow(i: number) {
		const r = rows[i];
		if (!r) return;
		focusRel = r.rel;
		if (r.isDir) toggle(r.rel);
		else onOpen(r.rel);
	}

	async function moveTo(i: number) {
		if (rows.length === 0) return;
		const at = Math.max(0, Math.min(rows.length - 1, i));
		focusRel = rows[at].rel;
		lastIdx = at;
		await tick();
		const el = scrollEl;
		if (!el) return;
		const top = at * ROW;
		if (top < el.scrollTop) el.scrollTop = top;
		else if (top + ROW > el.scrollTop + el.clientHeight) el.scrollTop = top + ROW - el.clientHeight;
	}

	function parentIndex(i: number): number {
		const d = rows[i].depth;
		for (let j = i - 1; j >= 0; j--) if (rows[j].depth < d) return j;
		return i;
	}

	function onKeydown(e: KeyboardEvent) {
		const r = rows[focusIdx];
		if (!r) return;
		if (isMentionKey(e, 'tree')) {
			e.preventDefault();
			const box = document.getElementById(`${idBase}-${focusIdx}`)?.getBoundingClientRect();
			mentionDraft.set({ root, rel: r.rel, range: null, isDir: r.isDir, at: { x: (box?.left ?? 0) + 24, y: (box?.bottom ?? 0) + 4 } });
			return;
		}
		const page = Math.max(1, Math.floor(height / ROW) - 1);
		switch (e.key) {
			case 'ArrowDown':
				moveTo(focusIdx + 1);
				break;
			case 'ArrowUp':
				moveTo(focusIdx - 1);
				break;
			case 'PageDown':
				moveTo(focusIdx + page);
				break;
			case 'PageUp':
				moveTo(focusIdx - page);
				break;
			case 'Home':
				moveTo(0);
				break;
			case 'End':
				moveTo(rows.length - 1);
				break;
			case 'ArrowRight':
				if (r.isDir && !r.expanded) toggle(r.rel);
				else if (r.isDir) moveTo(focusIdx + 1);
				break;
			case 'ArrowLeft':
				if (r.isDir && r.expanded) toggle(r.rel);
				else moveTo(parentIndex(focusIdx));
				break;
			case 'Enter':
			case ' ':
				activateRow(focusIdx);
				break;
			default:
				return;
		}
		e.preventDefault();
	}

	export function focus() {
		scrollEl?.focus();
	}
</script>

{#if error}
	<div class="state">
		<p>Folder tidak bisa dibaca: {error}</p>
		<button class="retry" onclick={reload}>Coba lagi</button>
	</div>
{:else if !loading && rows.length === 0}
	<p class="state">Folder kosong</p>
{:else}
	<div
		class="scroll"
		bind:this={scrollEl}
		bind:clientHeight={height}
		onscroll={(e) => (scrollTop = (e.currentTarget as HTMLElement).scrollTop)}
		role="tree"
		aria-label="File di {root}"
		tabindex="0"
		aria-activedescendant={focusIdx >= first && focusIdx < last ? `${idBase}-${focusIdx}` : undefined}
		onkeydown={onKeydown}
	>
		<div class="spacer" style:height="{rows.length * ROW}px">
			{#each slice as r, k (r.rel)}
				{@const i = first + k}
				{@const mark = markOf(r.rel, r.isDir, marks, dm)}
				<!-- Keyboard goes through the tree (aria-activedescendant), not each row. -->
				<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
				<div
					id="{idBase}-{i}"
					class="row"
					class:focused={i === focusIdx}
					class:ignored={r.ignored}
					style:top="{i * ROW}px"
					style:padding-left="{6 + r.depth * 12}px"
					role="treeitem"
					aria-level={r.depth + 1}
					aria-selected={i === focusIdx}
					aria-expanded={r.isDir ? r.expanded : undefined}
					title={r.rel}
					onclick={() => activateRow(i)}
				>
					<span class="chev" aria-hidden="true">
						{#if r.isDir}
							<HugeiconsIcon icon={r.expanded ? ArrowDown01Icon : ArrowRight01Icon} size={12} strokeWidth={2} />
						{/if}
					</span>
					<span class="icon" aria-hidden="true">
						<HugeiconsIcon
							icon={r.isDir ? (r.expanded ? FolderOpenIcon : Folder01Icon) : File01Icon}
							size={14}
							strokeWidth={1.8}
						/>
					</span>
					<span class="name mark-{mark ?? 'none'}">{r.name}</span>
					{#if mark}
						<span class="mark mark-{mark}" aria-hidden="true">{mark}</span>
						<span class="sr-only">, {MARK_TEXT[mark]}</span>
					{/if}
					{#if r.ignored}
						<span class="sr-only">, diabaikan</span>
					{/if}
				</div>
			{/each}
		</div>
	</div>
{/if}

<style>
	.scroll {
		flex: 1;
		min-height: 0;
		overflow: auto;
		outline: 0;
		--mark-M: var(--warn);
		--mark-A: var(--ok);
		--mark-U: #9fe0b8;
		--mark-D: #ee7d7d;
		--mark-C: #ee9a52;
		--mark-R: var(--working);
	}
	.scroll:focus-visible .row.focused {
		outline: 1px solid var(--working);
		outline-offset: -1px;
	}
	.spacer {
		position: relative;
		min-width: 100%;
	}
	.row {
		position: absolute;
		left: 0;
		right: 0;
		display: flex;
		align-items: center;
		gap: 4px;
		height: 22px;
		padding-right: 8px;
		color: var(--text);
		white-space: nowrap;
		cursor: pointer;
		user-select: none;
	}
	.row:hover {
		background: var(--line);
	}
	.row.focused {
		background: var(--tab-active);
	}
	.row.ignored {
		opacity: 0.5;
	}
	.chev {
		display: grid;
		place-items: center;
		width: 12px;
		flex-shrink: 0;
		color: var(--dim);
	}
	.icon {
		display: grid;
		place-items: center;
		flex-shrink: 0;
		color: var(--dim);
	}
	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.mark {
		flex-shrink: 0;
		width: 12px;
		font-family: var(--mono);
		font-size: 11px;
		font-weight: 600;
		text-align: center;
	}
	.mark-M {
		color: var(--mark-M);
	}
	.mark-A {
		color: var(--mark-A);
	}
	.mark-U {
		color: var(--mark-U);
	}
	.mark-D {
		color: var(--mark-D);
	}
	.mark-C {
		color: var(--mark-C);
	}
	.mark-R {
		color: var(--mark-R);
	}
	.state {
		margin: 0;
		padding: 12px;
		color: var(--dim);
		overflow-wrap: anywhere;
	}
	.state p {
		margin: 0 0 8px;
	}
	.retry {
		padding: 4px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		cursor: pointer;
	}
	.retry:hover {
		background: var(--line);
	}
</style>
