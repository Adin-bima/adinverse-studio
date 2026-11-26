<script module lang="ts">
	import type { Workspace } from '../lib/types';

	/** What a space item can ask the sidebar to do. */
	export type SpaceActions = {
		select: (ws: Workspace) => void;
		menu: (ws: Workspace, at: { x: number; y: number }) => void;
		startRename: (ws: Workspace) => void;
		/** Saves the new name; resolves once editing is over. */
		commitRename: (ws: Workspace, value: string) => Promise<void>;
		cancelRename: () => void;
		toggleFavorite: (ws: Workspace) => void;
	};
</script>

<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { GitBranchIcon, StarIcon } from '@hugeicons/core-free-icons';
	import { branches } from '../lib/branches';
	import { SPACE_COLORS } from '../lib/colors';
	import { menuPoint } from '../lib/menu-store';
	import { unseenText } from '../lib/seen';
	import { spaceFolder, spaceName, statusMarker } from '../lib/sidebar';
	import InlineRename from './InlineRename.svelte';

	let {
		ws,
		description,
		active,
		nested = false,
		renaming = false,
		color = null,
		favorite = false,
		unseen = false,
		actions
	}: {
		ws: Workspace;
		description: string;
		active: boolean;
		nested?: boolean;
		renaming?: boolean;
		/** Index into the space palette; null = no colour. */
		color?: number | null;
		favorite?: boolean;
		/** An agent in this space changed and was not looked at yet. */
		unseen?: boolean;
		actions: SpaceActions;
	} = $props();

	let btn = $state<HTMLButtonElement | null>(null);
	let wasRenaming = false;

	// After Enter/Esc the field is gone; give focus back to the item.
	$effect(() => {
		const now = renaming;
		if (wasRenaming && !now) {
			tick().then(() => {
				if (document.activeElement === document.body) btn?.focus();
			});
		}
		wasRenaming = now;
	});

	function onKeydown(e: KeyboardEvent) {
		if (e.key !== 'F2') return;
		e.preventDefault();
		actions.startRename(ws);
	}

	function onContextMenu(e: MouseEvent) {
		e.preventDefault();
		actions.menu(ws, menuPoint(e));
	}

	const marker = $derived(statusMarker(ws.agentStatus));
	const markerText = $derived(unseenText(marker.text, unseen));
	const branch = $derived(ws.worktree ? $branches[ws.worktree.checkoutPath] : null);
	const name = $derived(spaceName(ws));
	const linked = $derived(ws.worktree?.isLinkedWorktree ?? false);
	const showDesc = $derived(description.trim() !== '' && description !== name);
	// A renamed worktree still shows its folder name.
	const renamedFolder = $derived(spaceFolder(ws));
	// The worktree folder name stays visible while the label is edited.
	const folder = $derived(
		ws.worktree ? ws.worktree.checkoutPath.replace(/[\\/]+$/, '').split(/[\\/]/).pop() : undefined
	);
</script>

<li class="item" class:nested>
	{#if renaming}
		<div class="space editing">
			<span class="marker {marker.kind}" class:unseen aria-hidden="true"></span>
			<InlineRename
				value={ws.label}
				sub={folder}
				label="Nama space"
				onCommit={(v) => actions.commitRename(ws, v)}
				onCancel={actions.cancelRename}
			/>
		</div>
	{:else}
		<button
			bind:this={btn}
			data-ws={ws.id}
			class="space"
			class:active
			class:blocked={marker.kind === 'blocked'}
			aria-current={active ? 'true' : undefined}
			aria-keyshortcuts="F2"
			title={markerText}
			onclick={() => actions.select(ws)}
			ondblclick={() => actions.startRename(ws)}
			onkeydown={onKeydown}
			oncontextmenu={onContextMenu}
		>
			<span class="marker {marker.kind}" class:unseen aria-hidden="true"></span>
			<span class="text">
				<span class="name-row">
					{#if color !== null}
						<span class="cdot" style:background="var({SPACE_COLORS[color].token})" aria-hidden="true"></span>
					{/if}
					<span class="name">{name}</span>
					{#if linked}<span class="wt" aria-label="worktree">WT</span>{/if}
				</span>
				{#if renamedFolder}<span class="folder">{renamedFolder}</span>{/if}
				{#if branch}
					<span class="branch">
						<HugeiconsIcon icon={GitBranchIcon} size={12} strokeWidth={1.8} />
						<span>{branch}</span>
					</span>
				{/if}
				{#if showDesc}<span class="desc">{description}</span>{/if}
				<span class="sr-only">, {markerText}</span>
			</span>
		</button>
		<button
			class="fav"
			aria-pressed={favorite}
			aria-label={favorite ? `Hapus ${name} dari favorit` : `Favoritkan ${name}`}
			title={favorite ? 'Hapus dari favorit' : 'Favoritkan'}
			onclick={() => actions.toggleFavorite(ws)}
		>
			<HugeiconsIcon icon={StarIcon} size={14} strokeWidth={1.8} />
		</button>
	{/if}
</li>

<style>
	.item {
		position: relative;
		list-style: none;
	}
	.fav {
		position: absolute;
		top: 4px;
		right: 4px;
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--dim);
		opacity: 0;
		cursor: pointer;
	}
	.item:hover .fav,
	.item:focus-within .fav {
		opacity: 1;
	}
	.fav[aria-pressed='true'] {
		color: var(--warn);
	}
	.fav[aria-pressed='true'] :global(path) {
		fill: currentColor;
	}
	.fav:hover {
		color: var(--text);
		background: var(--line);
	}
	.cdot {
		flex-shrink: 0;
		align-self: center;
		width: 6px;
		height: 6px;
		border-radius: 2px;
	}
	.branch {
		display: flex;
		align-items: baseline;
		gap: 4px;
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		overflow-wrap: anywhere;
	}
	.branch :global(svg) {
		flex-shrink: 0;
		align-self: center;
	}
	.item.nested {
		margin-left: 12px;
		border-left: 1px solid var(--line);
		padding-left: 4px;
	}
	.space {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		width: 100%;
		padding: 5px 28px 5px 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.space:hover {
		background: var(--line);
	}
	.space.active {
		background: var(--tab-active);
	}
	.space.editing {
		cursor: default;
		background: var(--line);
	}
	.space:focus-visible {
		outline-offset: -2px;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name-row {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px 6px;
	}
	.name {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.blocked .name {
		font-weight: 600;
	}
	.wt {
		padding: 0 4px;
		border: 1px solid var(--line);
		border-radius: 3px;
		color: var(--dim);
		font-family: var(--mono);
		font-size: 10px;
		line-height: 14px;
	}
	.folder {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		overflow-wrap: anywhere;
	}
	.desc {
		color: var(--dim);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.space .marker {
		margin-top: 6px;
	}
</style>
