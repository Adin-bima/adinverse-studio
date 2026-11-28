<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowRight01Icon } from '@hugeicons/core-free-icons';
	import { menuPoint } from '../lib/menu-store';
	import type { StudioGroup, StudioRow } from '../lib/studio-sidebar';
	import TeamItem from './TeamItem.svelte';

	let {
		group,
		collapsed,
		activePane,
		onToggle,
		onMenu,
		onPick
	}: {
		group: StudioGroup;
		collapsed: boolean;
		activePane: string | null;
		onToggle: (key: string) => void;
		onMenu: (g: StudioGroup, at: { x: number; y: number }) => void;
		onPick: (row: StudioRow) => void;
	} = $props();

	const listId = $derived(`team-group-${group.key.replace(/[^a-zA-Z0-9_-]/g, '_')}`);
</script>

<li class="group">
	<div class="head">
		<button
			class="header"
			aria-expanded={!collapsed}
			aria-controls={listId}
			onclick={() => onToggle(group.key)}
			oncontextmenu={(e) => {
				e.preventDefault();
				onMenu(group, menuPoint(e));
			}}
		>
			<HugeiconsIcon icon={collapsed ? ArrowRight01Icon : ArrowDown01Icon} size={16} strokeWidth={1.8} />
			<span class="name">{group.name}</span>
			{#if group.auto}<span class="auto-tag">AUTO</span>{/if}
			<span class="meta">{group.rows.length} anggota{collapsed ? ' · tertutup' : ''}</span>
		</button>
	</div>
	<ul class="items" id={listId} aria-label={group.name} style="position: relative">
		{#if !collapsed}
			{#each group.rows as row (row.pane)}
				<TeamItem {row} active={row.pane === activePane} msgMark={null} chip={null} {onPick} />
			{/each}
		{/if}
	</ul>
</li>

<style>
	.group {
		list-style: none;
		margin-bottom: 4px;
	}
	.head {
		display: flex;
		border-radius: 6px;
	}
	.head:hover {
		background: var(--line);
	}
	.header {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 6px;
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
	.auto-tag {
		padding: 0 5px;
		border: 1px solid var(--ok);
		border-radius: 4px;
		color: var(--ok);
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.04em;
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
