<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Search01Icon, ViewIcon, ViewOffSlashIcon } from '@hugeicons/core-free-icons';
	import { keyResize, startDrag, type SpaceTarget } from '../lib/explorer';
	import { uiZoom } from '../lib/zoom';
	import { clampPanel, setShowIgnored, setTreeWidth, showIgnored, TREE_MIN, treeWidth } from '../lib/stores';
	import PathHeader from './PathHeader.svelte';
	import FileTree from './FileTree.svelte';

	let {
		target,
		edge,
		watchFiles = [],
		onOpen,
		onSearch
	}: {
		/** Focused space of the active session; null when there is none or it has no folder. */
		target: SpaceTarget | null;
		/** Side the resize handle sits on (the side facing the terminal). */
		edge: 'left' | 'right';
		watchFiles?: string[];
		onOpen: (root: string, rel: string) => void;
		onSearch: () => void;
	} = $props();

	let windowWidth = $state(0);
	const max = $derived(Math.max(TREE_MIN, Math.floor(((windowWidth || 1200) / $uiZoom) * 0.4)));
	const width = $derived(clampPanel($treeWidth, TREE_MIN, max, 260));
	const resize = (w: number) => setTreeWidth(clampPanel(w, TREE_MIN, max, 260));
	let tree = $state<ReturnType<typeof FileTree> | null>(null);

	export function focus() {
		tree?.focus();
	}

	/** Shows a file or folder (root-relative) in the tree. */
	export function revealPath(rel: string) {
		return tree?.revealPath(rel);
	}
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside id="explorer" class="explorer edge-{edge}" style:width="{width}px" aria-label="File">
	{#if target}
		<PathHeader title={target.title} path={target.root} />
		<div class="tools">
			<button
				class="tool icon-btn"
				aria-pressed={$showIgnored}
				aria-label="Tampilkan file tersembunyi"
				title={$showIgnored ? 'Sembunyikan file tersembunyi dan diabaikan' : 'Tampilkan file tersembunyi dan diabaikan'}
				onclick={() => setShowIgnored(!$showIgnored)}
			>
				<HugeiconsIcon icon={$showIgnored ? ViewIcon : ViewOffSlashIcon} size={16} strokeWidth={1.8} />
			</button>
			<button class="tool icon-btn" aria-label="Cari file" title="Cari file (Ctrl+Shift+O)" onclick={onSearch}>
				<HugeiconsIcon icon={Search01Icon} size={16} strokeWidth={1.8} />
			</button>
		</div>
		<FileTree
			bind:this={tree}
			root={target.root}
			showIgnored={$showIgnored}
			{watchFiles}
			onOpen={(rel) => onOpen(target.root, rel)}
		/>
	{:else}
		<p class="empty">Space ini belum punya folder.</p>
	{/if}

	<!-- A focusable separator is a widget (ARIA window splitter); Svelte's check treats it as static. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="handle {edge}"
		role="separator"
		aria-orientation="vertical"
		aria-label="Lebar panel file"
		aria-valuemin={TREE_MIN}
		aria-valuemax={max}
		aria-valuenow={width}
		tabindex="0"
		onpointerdown={(e) => startDrag(e, width, edge, resize, $uiZoom)}
		onkeydown={(e) => keyResize(e, width, edge, resize)}
	></div>
</aside>

<style>
	.explorer {
		position: relative;
		display: flex;
		flex-direction: column;
		flex: 0 1 auto;
		min-width: 180px;
		min-height: 0;
		background: var(--chrome);
	}
	.edge-left {
		border-left: 1px solid var(--line);
	}
	.edge-right {
		border-right: 1px solid var(--line);
	}
	.tools {
		display: flex;
		justify-content: flex-end;
		gap: 2px;
		padding: 0 6px 4px;
		border-bottom: 1px solid var(--line);
	}
	.tool {
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.tool:hover {
		background: var(--line);
		color: var(--text);
	}
	.tool[aria-pressed='true'] {
		color: var(--working);
	}
	.empty {
		margin: 0;
		padding: 12px;
		color: var(--dim);
	}
	.handle {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		z-index: 1;
		touch-action: none;
	}
	.handle.left {
		left: -3px;
	}
	.handle.right {
		right: -3px;
	}
	.handle:hover,
	.handle:focus-visible {
		background: var(--working);
		opacity: 0.5;
		outline: 0;
	}
</style>
