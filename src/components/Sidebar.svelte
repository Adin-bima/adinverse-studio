<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon, Search01Icon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { spaceDescription } from '../lib/describe';
	import { groupSpaces } from '../lib/grouping';
	import {
		blockedAgents,
		focusSpace,
		jumpToAgent,
		navError,
		workingAgents
	} from '../lib/navigate';
	import { filterGroups } from '../lib/search';
	import {
		activeSpaceCwd,
		clampWidth,
		filterByStatus,
		type StatusFilter
	} from '../lib/sidebar';
	import {
		active,
		collapsed,
		sessions,
		setSidebarWidth,
		sidebarWidth,
		toggleCollapsed,
		views
	} from '../lib/stores';
	import type { Workspace } from '../lib/types';
	import AgentList from './AgentList.svelte';
	import SpaceGroup from './SpaceGroup.svelte';
	import WorktreeForm from './WorktreeForm.svelte';

	const FILTERS: { id: StatusFilter; label: string }[] = [
		{ id: 'all', label: 'Semua' },
		{ id: 'active', label: 'Aktif' },
		{ id: 'blocked', label: 'Butuh kamu' }
	];

	let query = $state('');
	let filter = $state<StatusFilter>('all');
	let showWorktreeForm = $state(false);
	let createError = $state('');
	let creating = $state(false);
	let searchEl: HTMLInputElement;
	let worktreeBtn = $state<HTMLButtonElement | null>(null);
	let windowWidth = $state(0);
	// Stored width, held to half the window when the window is narrow.
	const width = $derived(clampWidth($sidebarWidth, windowWidth));

	async function closeWorktreeForm() {
		showWorktreeForm = false;
		await tick();
		worktreeBtn?.focus();
	}

	const session = $derived($active);
	const view = $derived(session ? ($views[session] ?? null) : null);
	const groups = $derived(view ? groupSpaces(view.workspaces) : []);
	const shown = $derived(view ? filterByStatus(filterGroups(groups, query, view), filter) : []);
	// One description per space per view update, not per render.
	const descriptions = $derived(
		view ? new Map(view.workspaces.map((w) => [w.id, spaceDescription(w, view)])) : new Map()
	);
	const collapsedKeys = $derived(new Set(session ? ($collapsed[session] ?? []) : []));
	// A search or status filter shows every match, whatever the collapse state.
	const ignoreCollapse = $derived(query.trim() !== '' || filter !== 'all');
	const activeId = $derived(view?.focusedWorkspaceId ?? null);

	const describe = (w: Workspace) => descriptions.get(w.id) ?? w.label;

	export async function focusSearch() {
		await tick();
		searchEl?.focus();
		searchEl?.select();
	}

	function onSearchKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && query) {
			e.preventDefault();
			query = '';
		}
	}

	function select(ws: Workspace) {
		if (session) focusSpace(session, ws.id);
	}

	async function newSpace() {
		if (!session || !view) return;
		const cwd = activeSpaceCwd(view) ?? $sessions.find((s) => s.name === session)?.dir ?? null;
		creating = true;
		createError = '';
		try {
			const params: Record<string, unknown> = { focus: true };
			if (cwd) params.cwd = cwd;
			await api.herdrCall(session, 'workspace.create', params);
		} catch (e) {
			createError = api.errorText(e);
		} finally {
			creating = false;
		}
	}

	// Resize handle: pointer drag or arrow keys.
	let drag: { x: number; w: number } | null = null;

	function onHandleDown(e: PointerEvent) {
		drag = { x: e.clientX, w: width };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onHandleMove(e: PointerEvent) {
		if (drag) setSidebarWidth(clampWidth(drag.w + e.clientX - drag.x, windowWidth));
	}
	function onHandleUp() {
		drag = null;
	}
	function onHandleKey(e: KeyboardEvent) {
		const step = e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0;
		if (!step) return;
		e.preventDefault();
		setSidebarWidth(clampWidth(width + step, windowWidth));
	}
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside class="sidebar" style:width="{width}px" aria-label="Sidebar">
	<div class="scroll">
		<div class="search">
			<HugeiconsIcon icon={Search01Icon} size={16} strokeWidth={1.8} />
			<input
				bind:this={searchEl}
				bind:value={query}
				type="search"
				placeholder="Cari space"
				aria-label="Cari space"
				autocomplete="off"
				spellcheck="false"
				onkeydown={onSearchKey}
			/>
		</div>

		{#if session}
			<h2 class="title">Space · {session}</h2>

			<div class="filters" role="group" aria-label="Filter status">
				{#each FILTERS as f (f.id)}
					<button
						class="chip"
						class:on={filter === f.id}
						aria-pressed={filter === f.id}
						onclick={() => (filter = f.id)}
					>
						{f.label}
					</button>
				{/each}
			</div>

			{#if $navError}<p class="error" role="alert">{$navError}</p>{/if}

			{#if !view}
				<p class="empty">Menunggu data session…</p>
			{:else if shown.length === 0}
				<p class="empty">{query.trim() ? 'Tidak ada space yang cocok' : 'Tidak ada space'}</p>
			{:else}
				<ul class="groups" aria-label="Space">
					{#each shown as group, index (group.key)}
						<SpaceGroup
							{group}
							{index}
							collapsed={!ignoreCollapse && collapsedKeys.has(group.key)}
							{describe}
							{activeId}
							onToggle={(key) => toggleCollapsed(session, key)}
							onSelect={select}
						/>
					{/each}
				</ul>
			{/if}

			{#if view}
				<div class="create">
					<button class="add" onclick={newSpace} disabled={creating}>
						<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
						Space
					</button>
					<button
						bind:this={worktreeBtn}
						class="add"
						onclick={() => (showWorktreeForm = !showWorktreeForm)}
						aria-expanded={showWorktreeForm}
						disabled={!activeId}
					>
						<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
						Worktree
					</button>
				</div>
				{#if createError}<p class="error" role="alert">{createError}</p>{/if}
				{#if showWorktreeForm && activeId}
					<WorktreeForm
						{session}
						workspaceId={activeId}
						onDone={closeWorktreeForm}
					/>
				{/if}
			{/if}
		{/if}

		<AgentList title="Agent butuh kamu" status="blocked" rows={$blockedAgents} onPick={jumpToAgent} />
		<AgentList title="Sedang jalan" status="working" rows={$workingAgents} onPick={jumpToAgent} />
	</div>

	<!-- A focusable separator is a widget (ARIA window splitter); Svelte's check treats it as static. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="handle"
		role="separator"
		aria-orientation="vertical"
		aria-label="Lebar sidebar"
		aria-valuemin={200}
		aria-valuemax={600}
		aria-valuenow={width}
		tabindex="0"
		onpointerdown={onHandleDown}
		onpointermove={onHandleMove}
		onpointerup={onHandleUp}
		onpointercancel={onHandleUp}
		onkeydown={onHandleKey}
	></div>
</aside>

<style>
	.sidebar {
		position: relative;
		display: flex;
		flex-shrink: 0;
		background: var(--chrome);
		border-right: 1px solid var(--line);
	}
	.scroll {
		flex: 1;
		min-width: 0;
		padding: 10px 8px 16px;
		overflow-y: auto;
		overflow-x: hidden;
		overflow-wrap: anywhere;
	}
	.search {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--dim);
	}
	.search:focus-within {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.search input {
		flex: 1;
		min-width: 0;
		padding: 6px 0;
		border: 0;
		outline: 0;
		background: none;
		color: var(--text);
		font: inherit;
	}
	.title {
		margin: 12px 0 6px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin: 0 0 8px;
		padding: 0 4px;
	}
	.chip {
		padding: 2px 10px;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.chip:hover {
		color: var(--text);
	}
	.chip.on {
		background: var(--tab-active);
		border-color: var(--tab-active);
		color: var(--text);
	}
	.groups {
		margin: 0;
		padding: 0;
	}
	.empty {
		margin: 4px 6px;
		color: var(--dim);
		font-size: 12px;
	}
	.error {
		margin: 4px 6px;
		color: var(--warn);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.create {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin-top: 6px;
	}
	.add {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 4px 10px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-weight: 500;
		cursor: pointer;
	}
	.add:hover:not(:disabled) {
		color: var(--text);
		background: var(--line);
	}
	.add:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.handle {
		position: absolute;
		top: 0;
		right: -3px;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		z-index: 1;
		touch-action: none;
	}
	.handle:hover,
	.handle:focus-visible {
		background: var(--working);
		opacity: 0.5;
		outline: 0;
	}
</style>
