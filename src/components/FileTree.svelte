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
	import { menuPoint, openMenu } from '../lib/menu-store';
	import { treeEntryMenu } from '../lib/menus';
	import { mentionDraft } from '../lib/send';
	import { revealRequest } from '../lib/stores';
	import { gitCache, RootSwitch, TREE_DWELL_MS, treeCache } from '../lib/tree-cache';
	import { DirRefresher, expandTargets, GIT_REFRESH_MAX_MS, GIT_REFRESH_MS, sameMarks, Trailing } from '../lib/tree-churn';
	import { dirMarks, forcedChain, listsForced, markOf, newerToken, visibleRows, withForced, type TreeNode } from '../lib/tree-state';
	import type { FsEntry, GitMark } from '../lib/types';
	import { viewportRect } from '../lib/uiscale';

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
	// Hidden/ignored paths a terminal link revealed while the filter is on (see `forcedChain`).
	let forced = new Set<string>();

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

	/**
	 * Folder reads for one generation (root + filter). Watcher-driven reloads are coalesced per
	 * folder, fresh temp files are held back, and a listing whose rows did not change is not
	 * committed, so an agent writing files does not make the tree flicker.
	 */
	function refresherFor(g: number) {
		const r = root;
		const ignored = showIgnored;
		return new DirRefresher({
			read: async (rel) => {
				// A folder above a revealed hidden/ignored path is read in full and cut down again.
				const full = !ignored && listsForced(rel, forced);
				const list = await api.fsListDir(r, rel, ignored || full);
				return full ? withForced(list, forced) : list;
			},
			current: (rel) => (g === gen ? children[rel] : undefined),
			commit: (rel, list) => {
				if (g !== gen) return;
				setChildren({ ...children, [rel]: list });
				if (rel === '') error = '';
			},
			failed: (rel, e) => {
				if (g !== gen) return;
				if (rel === '') error = api.errorText(e);
				else if (rel in children) {
					// Folder gone or unreadable: show it collapsed.
					const { [rel]: _gone, ...rest } = children;
					setChildren(rest);
					setExpanded(new Set([...expanded].filter((d) => d !== rel && !d.startsWith(rel + '/'))));
				}
			}
		});
	}
	let refresher = refresherFor(gen);

	/** Starts a new generation: older replies and pending watcher reloads are dropped. */
	function nextGen(): number {
		refresher.cancel();
		refresher = refresherFor(++gen);
		return gen;
	}

	async function load(rel: string, g = gen) {
		if (g !== gen) return;
		await refresher.load(rel);
		if (rel === '' && g === gen) loading = false;
	}

	async function loadGit(g = gen) {
		try {
			const r = root;
			const m = await api.fsGitStatus(r);
			if (g !== gen) return;
			gitCache.set(r, m);
			// Same marks (index.lock churn while an agent commits): keep the object, no re-render.
			if (!sameMarks(marks, m)) marks = m;
		} catch {
			if (g === gen && Object.keys(marks).length) marks = {};
		}
	}

	// Git refresh after watcher events: 500 ms trailing, at most 2 s behind a steady stream.
	const gitSoon = new Trailing(GIT_REFRESH_MS, GIT_REFRESH_MAX_MS, () => loadGit());

	/** The listed entry for `rel`, from its parent folder's listing. */
	function entryOf(rel: string): FsEntry | undefined {
		if (rel === '') return undefined;
		const cut = rel.lastIndexOf('/');
		return children[cut < 0 ? '' : rel.slice(0, cut)]?.find((e) => e.rel === rel);
	}

	function setExpanded(next: Set<string>) {
		expanded = next;
		expandedByRoot.set(root, next);
	}

	function withoutForced(all: Record<string, FsEntry[]>): Record<string, FsEntry[]> {
		const out: Record<string, FsEntry[]> = {};
		for (const [rel, list] of Object.entries(all)) out[rel] = list.filter((e) => !(e.ignored && forced.has(e.rel)));
		return out;
	}

	/** Listings of the shown root; also kept in the per-root cache for switching back. */
	function setChildren(next: Record<string, FsEntry[]>) {
		children = next;
		// A temporary reveal (`forced`) is not cached: switching back shows the filtered tree.
		treeCache.put(root, showIgnored, forced.size && !showIgnored ? withoutForced(next) : next);
	}

	/** Reads everything again now (retry button). */
	export function reload() {
		const g = nextGen();
		switcher.cancel();
		loading = true;
		children = {};
		error = '';
		expanded = expandedByRoot.get(root) ?? new Set();
		load('', g);
		for (const d of expanded) load(d, g);
		loadGit(g);
	}

	const switcher = new RootSwitch(treeCache, gitCache);
	// Root and filter the cache entry being shown belongs to; left when either changes.
	let shownKey: { root: string; ignored: boolean } | null = null;

	// New root (space switch) or ignored filter: cached tree at once, reads only after a short
	// dwell (rapid switching reads nothing) and only for what is missing or out of date.
	$effect(() => {
		void root;
		void showIgnored;
		untrack(() => {
			forced = new Set();
			const first = shownKey === null;
			if (shownKey) treeCache.leave(shownKey.root, shownKey.ignored);
			shownKey = { root, ignored: showIgnored };
			treeCache.attach(root, showIgnored);
			focusRel = null;
			lastIdx = 0;
			scrollTop = 0;
			if (scrollEl) scrollEl.scrollTop = 0;
			const g = nextGen();
			error = '';
			expanded = expandedByRoot.get(root) ?? new Set();
			const view = switcher.switchTo(root, showIgnored, (need) => {
				if (g !== gen) return;
				if (need.tree || !children['']) load('', g);
				for (const d of expanded) if (need.tree || !children[d]) load(d, g);
				if (need.git) loadGit(g);
			}, first ? 0 : TREE_DWELL_MS);
			children = view.children ?? {};
			marks = view.marks ?? {};
			loading = !view.children?.[''];
		});
	});

	let watchGen: number | null = null;
	let destroyed = false;

	// Watch the root and every opened, loaded folder that is on screen (an expanded ignored
	// build folder is not watched while ignored files are hidden). Keyed by string so reloads
	// don't re-send.
	const watchKey = $derived.by(() => {
		const onScreen = new Set(rows.map((r) => r.rel));
		const dirs = [...expanded].filter((d) => children[d] && onScreen.has(d));
		return JSON.stringify([root, watchFiles, ['', ...dirs].sort()]);
	});
	$effect(() => {
		const [r, files, dirs] = JSON.parse(watchKey) as [string, string[], string[]];
		// Same dwell as the tree: rapid space switches do not re-arm the watcher each time.
		const t = setTimeout(() => {
			api.fsWatchSet(r, files, dirs).then(
				(w) => {
					watchGen = newerToken(watchGen, w.token);
					// Unmounted while the set was in flight: undo it.
					if (destroyed) api.fsWatchClear(w.token).catch(() => {});
				},
				(e) => console.error('fs_watch_set', e)
			);
		}, TREE_DWELL_MS);
		return () => clearTimeout(t);
	});

	onMount(() =>
		onDirChange((e) => {
			if (e.root !== root) return;
			if (e.rel in children) refresher.changed(e.rel);
			// Changes inside an ignored folder (build output) do not change git marks.
			if (entryOf(e.rel)?.ignored) return;
			gitCache.invalidate(root);
			gitSoon.request('');
		})
	);

	onDestroy(() => {
		gitSoon.cancel();
		refresher.cancel();
		switcher.cancel();
		// Late listings and git replies are dropped (they check gen) and the root is no longer
		// trusted as watched.
		gen++;
		if (shownKey) treeCache.leave(shownKey.root, shownKey.ignored);
		destroyed = true;
		if (watchGen !== null) api.fsWatchClear(watchGen).catch(() => {});
	});

	function toggle(rel: string) {
		const next = new Set(expanded);
		if (next.has(rel)) next.delete(rel);
		else {
			next.add(rel);
			// Collapsed folders are not watched: read it and its open subfolders again (rows that
			// did not change are not re-committed, so this stays cheap).
			for (const d of expandTargets(rel, next)) load(d);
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

	/** The Alt+K mention of a row; `at` (a right-click point) replaces the spot under the row. */
	function mentionRow(i: number, at?: { x: number; y: number }) {
		const r = rows[i];
		if (!r) return;
		const row = document.getElementById(`${idBase}-${i}`);
		// Viewport px: the explorer sits inside the UI zoom, the popover converts back.
		const box = row ? viewportRect(row) : null;
		mentionDraft.set({ root, rel: r.rel, range: null, isDir: r.isDir, at: at ?? { x: (box?.left ?? 0) + 24, y: (box?.bottom ?? 0) + 4 } });
	}

	function onRowMenu(e: MouseEvent, i: number) {
		const r = rows[i];
		if (!r) return;
		e.preventDefault();
		focusRel = r.rel;
		lastIdx = i;
		const at = menuPoint(e);
		openMenu(treeEntryMenu(r.rel), at, (id) => {
			if (id === 'mention') mentionRow(i, at);
		});
	}

	function onKeydown(e: KeyboardEvent) {
		const r = rows[focusIdx];
		if (!r) return;
		if (isMentionKey(e, 'tree')) {
			e.preventDefault();
			mentionRow(focusIdx);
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

	/**
	 * Shows `rel` (a file or folder under the root): opens every folder above it (and the folder
	 * itself), selects its row and scrolls it into view. Focus stays where it is.
	 */
	export async function revealPath(rel: string) {
		const g = gen;
		const parts = rel.split('/').filter(Boolean);
		const dirs = [''];
		for (let i = 1; i < parts.length; i++) dirs.push(parts.slice(0, i).join('/'));
		for (const d of dirs) {
			if (!children[d]) await load(d, g);
			if (g !== gen) return;
		}
		// Filtered out (hidden or ignored): show just this path, marked, and list its folders again.
		const chain = forcedChain(rel);
		const listed = chain.every((c, i) => (children[dirs[i]] ?? []).some((e) => e.rel === c));
		if (!listed && !showIgnored) {
			forced = new Set([...forced, ...chain]);
			for (const d of dirs) {
				await load(d, g);
				if (g !== gen) return;
			}
		}
		// The target is a folder when its parent lists it so; then open it too.
		const isDir = rel !== '' && (children[dirs[dirs.length - 1]] ?? []).some((e) => e.rel === rel && e.isDir);
		const next = new Set(expanded);
		for (const d of dirs) if (d) next.add(d);
		if (isDir) {
			next.add(rel);
			if (!children[rel]) void load(rel, g);
		}
		setExpanded(next);
		await tick();
		if (g !== gen) return;
		const i = rows.findIndex((r) => r.rel === rel);
		if (i < 0) return;
		focusRel = rel;
		lastIdx = i;
		await tick();
		const el = scrollEl;
		if (!el) return;
		// Centered, so the row is easy to spot.
		el.scrollTop = Math.max(0, i * ROW - Math.max(0, (el.clientHeight - ROW) / 2));
	}

	// A terminal link asked to show a path under this root; the request may predate this tree.
	$effect(() => {
		const r = $revealRequest;
		if (!r) return;
		if (r.root !== root) {
			// A tree of another root is showing: the request would only fire later, out of the blue.
			untrack(() => {
				if ($revealRequest === r) revealRequest.set(null);
			});
			return;
		}
		untrack(() => {
			revealRequest.set(null);
			void revealPath(r.rel);
		});
	});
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
					oncontextmenu={(e) => onRowMenu(e, i)}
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
					{#if r.isLink}
						<span class="link" aria-hidden="true">↗</span>
						<span class="sr-only">, tautan simbolik</span>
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
	.link {
		flex-shrink: 0;
		margin-left: 4px;
		font-size: 10px;
		color: var(--dim);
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
