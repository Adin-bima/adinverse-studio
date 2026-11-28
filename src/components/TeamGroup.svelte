<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowRight01Icon } from '@hugeicons/core-free-icons';
	import { menuPoint } from '../lib/menu-store';
	import type { StudioGroup, StudioRow } from '../lib/studio-sidebar';
	import { FLIGHT_MS, type Flight } from '../lib/msg-flight';
	import TeamItem from './TeamItem.svelte';

	let {
		group,
		collapsed,
		activePane,
		onToggle,
		onMenu,
		onPick,
		flights,
		marks,
		chips
	}: {
		group: StudioGroup;
		collapsed: boolean;
		activePane: string | null;
		onToggle: (key: string) => void;
		onMenu: (g: StudioGroup, at: { x: number; y: number }) => void;
		onPick: (row: StudioRow) => void;
		/** Flights of this team in their fly phase. */
		flights: Flight[];
		marks: Map<string, 'from' | 'to'>;
		chips: Map<string, string>;
	} = $props();

	/** Starts at the sender row; one frame later moves to the receiver row (no loop). */
	function fly(node: HTMLElement, f: Flight) {
		node.style.transform = `translateY(${f.fromY}px)`;
		// Commit the start position first, or the browser may skip the transition.
		void node.getBoundingClientRect();
		const id = requestAnimationFrame(() => {
			node.style.transition = `transform ${FLIGHT_MS}ms cubic-bezier(0.4, 0, 0.2, 1)`;
			node.style.transform = `translateY(${f.toY}px)`;
		});
		return { destroy: () => cancelAnimationFrame(id) };
	}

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
	<ul class="items" id={listId} aria-label={group.name} data-team={group.name} style="position: relative">
		{#if !collapsed}
			{#each group.rows as row (row.pane)}
				<TeamItem {row} active={row.pane === activePane} msgMark={marks.get(row.pane) ?? null} chip={chips.get(row.pane) ?? null} {onPick} />
			{/each}
		{/if}
		{#each flights as f (f.id)}
			<span class="msg-dot" aria-hidden="true" use:fly={f}></span>
		{/each}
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
	.msg-dot {
		position: absolute;
		right: 6px;
		top: 0;
		width: 9px;
		height: 9px;
		margin-top: -4px;
		border-radius: 50%;
		background: var(--msg);
		box-shadow: 0 0 0 3px var(--msg-faded);
		pointer-events: none;
		z-index: 2;
	}
	@media (prefers-reduced-motion: reduce) {
		.msg-dot {
			display: none;
		}
	}
</style>
