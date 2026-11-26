<script lang="ts">
	import { statusMarker, spaceName } from '../lib/sidebar';
	import type { Workspace } from '../lib/types';

	let {
		ws,
		description,
		active,
		nested = false,
		onSelect
	}: {
		ws: Workspace;
		description: string;
		active: boolean;
		nested?: boolean;
		onSelect: (ws: Workspace) => void;
	} = $props();

	const marker = $derived(statusMarker(ws.agentStatus));
	const name = $derived(spaceName(ws));
	const linked = $derived(ws.worktree?.isLinkedWorktree ?? false);
	const showDesc = $derived(description.trim() !== '' && description !== name);
</script>

<li class="item" class:nested>
	<button
		class="space"
		class:active
		class:blocked={marker.kind === 'blocked'}
		aria-current={active ? 'true' : undefined}
		title={marker.text}
		onclick={() => onSelect(ws)}
	>
		<span class="marker {marker.kind}" aria-hidden="true"></span>
		<span class="text">
			<span class="name-row">
				<span class="name">{name}</span>
				{#if linked}<span class="wt" aria-label="worktree">WT</span>{/if}
			</span>
			{#if showDesc}<span class="desc">{description}</span>{/if}
			<span class="sr-only">, {marker.text}</span>
		</span>
	</button>
</li>

<style>
	.item {
		list-style: none;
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
		padding: 5px 8px;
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
	.desc {
		color: var(--dim);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.space .marker {
		margin-top: 6px;
	}
</style>
