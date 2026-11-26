<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowRight01Icon } from '@hugeicons/core-free-icons';
	import type { SpaceGroup } from '../lib/grouping';
	import type { Workspace } from '../lib/types';
	import SpaceItem from './SpaceItem.svelte';

	let {
		group,
		index,
		collapsed,
		describe,
		activeId,
		onToggle,
		onSelect
	}: {
		group: SpaceGroup;
		/** Position in the list; ids must not carry repo paths. */
		index: number;
		/** Effective state: false while a search is active. */
		collapsed: boolean;
		describe: (ws: Workspace) => string;
		activeId: string | null;
		onToggle: (key: string) => void;
		onSelect: (ws: Workspace) => void;
	} = $props();

	const isOther = $derived(group.key === '');
	const count = $derived(isOther ? group.others.length : group.worktrees.length);
	const listId = $derived(`space-group-${index}`);
</script>

<li class="group">
	<button
		class="header"
		aria-expanded={!collapsed}
		aria-controls={listId}
		onclick={() => onToggle(group.key)}
	>
		<HugeiconsIcon icon={collapsed ? ArrowRight01Icon : ArrowDown01Icon} size={16} strokeWidth={1.8} />
		<span class="name">{group.name}</span>
		<span class="meta">
			{isOther ? `${count} space` : `${count} worktree`}{collapsed ? ' · tertutup' : ''}
		</span>
	</button>
	<ul class="items" id={listId} aria-label={group.name}>
		{#if group.main}
			<SpaceItem
				ws={group.main}
				description={describe(group.main)}
				active={group.main.id === activeId}
				{onSelect}
			/>
		{/if}
		{#if !collapsed}
			{#each group.worktrees as ws (ws.id)}
				<SpaceItem
					{ws}
					description={describe(ws)}
					active={ws.id === activeId}
					nested={!!group.main}
					{onSelect}
				/>
			{/each}
			{#each group.others as ws (ws.id)}
				<SpaceItem {ws} description={describe(ws)} active={ws.id === activeId} {onSelect} />
			{/each}
		{/if}
	</ul>
</li>

<style>
	.group {
		list-style: none;
		margin-bottom: 4px;
	}
	.header {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 6px;
		width: 100%;
		padding: 4px 6px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		font-weight: 600;
		text-align: left;
		cursor: pointer;
	}
	.header:hover {
		color: var(--text);
		background: var(--line);
	}
	.header:focus-visible {
		outline-offset: -2px;
	}
	.name {
		flex: 1;
		min-width: 0;
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.meta {
		font-weight: 400;
		overflow-wrap: anywhere;
	}
	.items {
		margin: 0;
		padding: 0;
	}
	.items:empty {
		display: none;
	}
</style>
