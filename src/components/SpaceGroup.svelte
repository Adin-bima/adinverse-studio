<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowRight01Icon, Cancel01Icon, Sorting01Icon } from '@hugeicons/core-free-icons';
	import { colorOf, SPACE_COLORS } from '../lib/colors';
	import type { SpaceGroup } from '../lib/grouping';
	import { anchorBelow, menuPoint } from '../lib/menu-store';
	import { selectedLabel } from '../lib/space-select';
	import { SORT_FIRST } from '../lib/space-move';
	import { SORT_MODES, type SortMode } from '../lib/space-sort';
	import type { Workspace } from '../lib/types';
	import SpaceItem, { type SpaceActions } from './SpaceItem.svelte';

	let {
		group,
		index,
		collapsed,
		describe,
		activeId,
		renamingId,
		onToggle,
		onMenu,
		session,
		colors,
		favIds,
		favDone,
		unseenIds,
		selectedIds,
		sortMode,
		onSort,
		onClearSelection,
		actions
	}: {
		group: SpaceGroup;
		/** Position in the list; ids must not carry repo paths. */
		index: number;
		/** Effective state: false while a search is active. */
		collapsed: boolean;
		describe: (ws: Workspace) => string;
		activeId: string | null;
		/** Space whose name is being edited. */
		renamingId: string | null;
		onToggle: (key: string) => void;
		onMenu: (group: SpaceGroup, at: { x: number; y: number }) => void;
		session: string;
		colors: Record<string, number>;
		/** Ids of favourite spaces in this session. */
		favIds: Set<string>;
		/** Workspace id to its favorite done state (favorites only). */
		favDone: Map<string, boolean>;
		/** Ids of spaces with an unseen agent. */
		unseenIds: Set<string>;
		/** Selected spaces of this group (empty when the selection is elsewhere). */
		selectedIds: Set<string>;
		sortMode: SortMode;
		onSort: (group: SpaceGroup, at: { x: number; y: number }) => void;
		onClearSelection: () => void;
		actions: SpaceActions;
	} = $props();

	const isOther = $derived(group.key === '');
	const count = $derived(isOther ? group.others.length : group.worktrees.length);
	const first = $derived(group.main ?? group.worktrees[0]);
	const strip = $derived(!isOther && first ? colorOf(colors, session, first) : null);
	const colorFor = (ws: Workspace) => colorOf(colors, session, ws);
	const listId = $derived(`space-group-${index}`);
	const selCount = $derived(selectedIds.size);
	const sortLabel = $derived(SORT_MODES.find((m) => m.id === sortMode)?.label ?? '');
	// Drag reorder follows herdr's order only.
	const dragHint = $derived(sortMode === 'herdr' ? null : SORT_FIRST);
	const sortTitle = $derived(sortMode === 'herdr' ? 'Urutkan' : `Urutkan (${sortLabel})`);
</script>

<li class="group">
	<div class="head" class:stripped={strip !== null} style:--strip={strip !== null ? `var(${SPACE_COLORS[strip].token})` : undefined}>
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
			<span class="meta">
				{isOther ? `${count} space` : `${count} worktree`}{collapsed ? ' · tertutup' : ''}{sortMode !== 'herdr' ? ` · ${sortLabel}` : ''}
			</span>
		</button>
		{#if selCount > 0}
			<span class="picked" role="status">{selectedLabel(selCount)}</span>
			<button
				class="tool icon-btn"
				aria-label="Batal pilih"
				title="Batal pilih (Esc)"
				onclick={(e) => {
					e.stopPropagation();
					onClearSelection();
				}}
			>
				<HugeiconsIcon icon={Cancel01Icon} size={14} strokeWidth={1.8} />
			</button>
		{/if}
		<button
			class="tool icon-btn"
			class:on={sortMode !== 'herdr'}
			aria-label={sortTitle}
			title={sortTitle}
			aria-haspopup="menu"
			onclick={(e) => {
				e.stopPropagation();
				onSort(group, anchorBelow(e.currentTarget));
			}}
		>
			<HugeiconsIcon icon={Sorting01Icon} size={16} strokeWidth={1.8} />
		</button>
	</div>
	<ul class="items" id={listId} aria-label={group.name} role="listbox" aria-multiselectable="true">
		{#if group.main}
			<SpaceItem
				ws={group.main}
				description={describe(group.main)}
				active={group.main.id === activeId}
				renaming={group.main.id === renamingId}
				color={colorFor(group.main)}
				favorite={favIds.has(group.main.id)}
				favDone={favDone.get(group.main.id) ?? null}
				unseen={unseenIds.has(group.main.id)}
				selected={selectedIds.has(group.main.id)}
				{actions}
			/>
		{/if}
		{#if !collapsed}
			{#each group.worktrees as ws (ws.id)}
				<SpaceItem
					{ws}
					description={describe(ws)}
					active={ws.id === activeId}
					nested={!!group.main}
					renaming={ws.id === renamingId}
					color={colorFor(ws)}
					favorite={favIds.has(ws.id)}
					favDone={favDone.get(ws.id) ?? null}
					unseen={unseenIds.has(ws.id)}
					selected={selectedIds.has(ws.id)}
					{dragHint}
					{actions}
				/>
			{/each}
			{#each group.others as ws (ws.id)}
				<SpaceItem
					{ws}
					description={describe(ws)}
					active={ws.id === activeId}
					renaming={ws.id === renamingId}
					color={colorFor(ws)}
					favorite={favIds.has(ws.id)}
					favDone={favDone.get(ws.id) ?? null}
					unseen={unseenIds.has(ws.id)}
					selected={selectedIds.has(ws.id)}
					{dragHint}
					{actions}
				/>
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
		align-items: flex-start;
		gap: 2px;
		border-radius: 6px;
	}
	.head.stripped {
		box-shadow: inset 3px 0 0 var(--strip);
	}
	.head:hover {
		background: var(--line);
	}
	.picked {
		align-self: center;
		padding: 0 2px;
		color: var(--working);
		font-size: 11px;
		font-weight: 600;
		white-space: nowrap;
	}
	.tool {
		display: grid;
		flex-shrink: 0;
		place-items: center;
		width: 24px;
		height: 24px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.tool:hover {
		color: var(--text);
		background: var(--tab-active);
	}
	.tool.on {
		color: var(--working);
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
