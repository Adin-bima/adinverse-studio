<script lang="ts">
	import { onDestroy, tick, untrack } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon, Search01Icon } from '@hugeicons/core-free-icons';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import * as api from '../lib/api';
	import { branches, loadBranches, syncWatched } from '../lib/branches';
	import { colorKey, colorOf, visibleColors } from '../lib/colors';
	import { favoriteIds, toggleFavorite } from '../lib/favorites';
	import { placeOf } from '../lib/places';
	import { unseenWorkspaces } from '../lib/seen';
	import { spaceDescription } from '../lib/describe';
	import { groupSpaces, type SpaceGroup as Group } from '../lib/grouping';
	import { askConfirm, askConfirmLive, openMenu, updateOpenMenu } from '../lib/menu-store';
	import {
		closeSpaceNeedsConfirm,
		groupMenu,
		spaceAutoName,
		spaceMenu,
		spacePath
	} from '../lib/menus';
	import { resizeDelta } from '../lib/panels';
	import { renameParams } from '../lib/rename';
	import { toast } from '../lib/toast';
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
		spaceName,
		type StatusFilter
	} from '../lib/sidebar';
	import {
		active,
		collapsed,
		prefs,
		seenMap,
		sessions,
		setSidebarWidth,
		sidebarWidth,
		toggleCollapsed,
		updatePrefs,
		views
	} from '../lib/stores';
	import type { Workspace } from '../lib/types';
	import AgentList from './AgentList.svelte';
	import FavoritesList from './FavoritesList.svelte';
	import SpaceGroup from './SpaceGroup.svelte';
	import type { SpaceActions } from './SpaceItem.svelte';
	import WorktreeForm from './WorktreeForm.svelte';
	import ReminderForm from './ReminderForm.svelte';
	import RemindersList from './RemindersList.svelte';
	import { reminderForm } from '../lib/reminders';
	import { formTarget, openQueueForm, queue, queuePanelOpen, queuedCount, runningCount } from '../lib/queue';

	const FILTERS: { id: StatusFilter; label: string }[] = [
		{ id: 'all', label: 'Semua' },
		{ id: 'active', label: 'Aktif' },
		{ id: 'blocked', label: 'Butuh kamu' }
	];

	let query = $state('');
	let filter = $state<StatusFilter>('all');
	let showWorktreeForm = $state(false);
	/** Space the worktree form branches from; null = the focused space. */
	let worktreeFrom = $state<string | null>(null);
	let renamingId = $state<string | null>(null);
	let createError = $state('');
	let creating = $state(false);
	let searchEl: HTMLInputElement;
	let worktreeBtn = $state<HTMLButtonElement | null>(null);
	let windowWidth = $state(0);
	// Stored width, held to half the window when the window is narrow.
	const width = $derived(clampWidth($sidebarWidth, windowWidth));

	async function closeWorktreeForm() {
		showWorktreeForm = false;
		worktreeFrom = null;
		await tick();
		worktreeBtn?.focus();
	}

	const session = $derived($active);
	const view = $derived(session ? ($views[session] ?? null) : null);
	const groups = $derived(view ? groupSpaces(view.workspaces) : []);
	const shown = $derived(view ? filterByStatus(filterGroups(groups, query, view, $branches), filter) : []);
	// One description per space per view update, not per render.
	const descriptions = $derived(
		view ? new Map(view.workspaces.map((w) => [w.id, spaceDescription(w, view)])) : new Map()
	);
	const collapsedKeys = $derived(new Set(session ? ($collapsed[session] ?? []) : []));
	// A search or status filter shows every match, whatever the collapse state.
	const ignoreCollapse = $derived(query.trim() !== '' || filter !== 'all');
	const activeId = $derived(view?.focusedWorkspaceId ?? null);

	const describe = (w: Workspace) => descriptions.get(w.id) ?? w.label;
	const formWorkspace = $derived(worktreeFrom ?? activeId);

	// Stable while unrelated prefs (seen markers) change, so items are not re-rendered.
	// A plain-space color whose space is in another folder is hidden, not dropped.
	const colorMap = $derived(
		visibleColors({ colors: $prefs.colors, colorPaths: $prefs.colorPaths ?? {} }, $views)
	);
	const favSpaces = $derived($prefs.favoriteSpaces);
	// One scan per view or seen change, not one per space item.
	const unseenIds = $derived(
		session && view ? unseenWorkspaces(session, view.panes, $seenMap) : new Set<string>()
	);
	const favIds = $derived(session ? favoriteIds(favSpaces, session, view ?? undefined) : new Set<string>());

	// Checkouts of the active session: watched for HEAD changes, branch read once.
	const wtPathsKey = $derived(
		[...new Set((view?.workspaces ?? []).flatMap((w) => (w.worktree ? [w.worktree.checkoutPath] : [])))].join('\n')
	);
	$effect(() => {
		const key = wtPathsKey;
		untrack(() => {
			const paths = key ? key.split('\n') : [];
			api.watchHeads(paths).catch((e) => console.error('watch_heads', e));
			syncWatched(paths);
		});
	});
	// A newly focused space gets a fresh read, in case a change was missed.
	const focusedPath = $derived(
		view?.workspaces.find((w) => w.id === activeId)?.worktree?.checkoutPath ?? null
	);
	$effect(() => {
		const path = focusedPath;
		if (path) untrack(() => loadBranches([path], true));
	});

	/** Runs a menu action; a failure becomes a toast. */
	async function attempt(fn: () => Promise<unknown>) {
		try {
			await fn();
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	/** `place` is the space folder for a `ws:` key (see refreshColors). */
	function setColor(key: string, pick: string, place: string | null = null) {
		const colors = { ...$prefs.colors };
		const colorPaths = { ...$prefs.colorPaths };
		if (pick === 'none') delete colors[key];
		else colors[key] = Number(pick);
		if (pick === 'none' || !place) delete colorPaths[key];
		else colorPaths[key] = place;
		updatePrefs({ colors, colorPaths });
	}

	const BRANCH_TIMEOUT_MS = 2000;

	const branchTimers = new Set<ReturnType<typeof setTimeout>>();
	onDestroy(() => {
		branchTimers.forEach(clearTimeout);
		branchTimers.clear();
	});

	/** Branch of a checkout, or null when unknown or slower than 2 s. */
	function branchOf(path: string): Promise<string | null> {
		let timer: ReturnType<typeof setTimeout> | undefined;
		const timeout = new Promise<null>((r) => {
			timer = setTimeout(() => r(null), BRANCH_TIMEOUT_MS);
			branchTimers.add(timer);
		});
		return Promise.race([api.gitBranch(path).catch(() => null), timeout]).finally(() => {
			clearTimeout(timer);
			if (timer !== undefined) branchTimers.delete(timer);
		});
	}

	// The menu opens at once; the branch fills the header when git answers.
	function spaceMenuAt(ws: Workspace, at: { x: number; y: number }) {
		if (!session || !view) return;
		const s = session;
		const favorite = favIds.has(ws.id);
		const queueable = formTarget(view, ws.id) !== null;
		const build = (branch: string | null) =>
			spaceMenu(ws, { branch, favorite, colorIndex: colorOf(colorMap, s, ws), queueable });
		const path = ws.worktree?.checkoutPath;
		const first = build(path ? ($branches[path] ?? null) : null);
		openMenu(first, at, (id) => onSpacePick(s, ws, id));
		if (path) {
			branchOf(path).then((branch) => {
				if (branch) updateOpenMenu(first, build(branch));
			});
		}
	}

	/** Space ids in list order, as shown (collapsed groups keep only their main checkout). */
	const visibleIds = $derived(
		shown.flatMap((g) => {
			const closed = !ignoreCollapse && collapsedKeys.has(g.key);
			const ids = g.main ? [g.main.id] : [];
			if (!closed) ids.push(...g.worktrees.map((w) => w.id), ...g.others.map((w) => w.id));
			return ids;
		})
	);
	let listEl = $state<HTMLUListElement | null>(null);
	/** After a close or worktree removal: where focus goes once the space is gone. */
	let focusAfterGone: { gone: string; next: string | null } | null = null;

	function rememberNeighbour(id: string) {
		const i = visibleIds.indexOf(id);
		const next = i < 0 ? null : (visibleIds[i + 1] ?? visibleIds[i - 1] ?? null);
		focusAfterGone = { gone: id, next };
	}

	$effect(() => {
		const v = view;
		const f = focusAfterGone;
		if (!f || !v || v.workspaces.some((w) => w.id === f.gone)) return;
		focusAfterGone = null;
		tick().then(() => {
			// Only when focus was lost with the removed item, never stolen from elsewhere.
			const cur = document.activeElement;
			if (cur && cur !== document.body) return;
			const btn = f.next
				? listEl?.querySelector<HTMLElement>(`[data-ws="${CSS.escape(f.next)}"]`)
				: null;
			(btn ?? listEl)?.focus();
		});
	});

	function onSpacePick(s: string, ws: Workspace, id: string) {
		const v = $views[s];
		if (!v) return;
		if (id.startsWith('color:')) {
			const key = colorKey(s, ws);
			setColor(key, id.slice(6), key.startsWith('ws:') ? placeOf(v, ws) : null);
			return;
		}
		const path = spacePath(v, ws);
		switch (id) {
			case 'favorite':
			case 'unfavorite':
				spaceActions.toggleFavorite(ws);
				break;
			case 'rename':
				renamingId = ws.id;
				break;
			case 'newTab':
				attempt(() => api.herdrCall(s, 'tab.create', { workspace_id: ws.id, focus: true }));
				break;
			case 'queue':
				if (!openQueueForm(v, ws.id)) toast('Space ini belum punya folder untuk task');
				break;
			case 'copyPath':
				if (!path) toast('Path space tidak diketahui');
				else attempt(async () => {
					await writeText(path);
					toast('Path disalin');
				});
				break;
			case 'openFolder':
				if (!path) toast('Path space tidak diketahui');
				else attempt(() => api.openPath(path));
				break;
			case 'close':
				attempt(() => closeSpace(s, ws));
				break;
			case 'removeWorktree':
				attempt(() => removeWorktree(s, ws));
				break;
		}
	}

	async function closeSpace(s: string, ws: Workspace) {
		const v = $views[s];
		const need = v ? closeSpaceNeedsConfirm(v, ws.id) : null;
		if (need) {
			const ok = await askConfirm({
				title: `Tutup space ${spaceName(ws)}?`,
				body: `${need.working} agent masih bekerja. Agent di space ini akan berhenti.`,
				confirmLabel: 'Tutup space',
				danger: true
			});
			if (!ok) return;
		}
		rememberNeighbour(ws.id);
		try {
			await api.herdrCall(s, 'workspace.close', { workspace_id: ws.id });
		} catch (e) {
			focusAfterGone = null;
			throw e;
		}
	}

	async function removeWorktree(s: string, ws: Workspace) {
		if (!ws.worktree) return;
		const path = ws.worktree.checkoutPath;
		// The dialog opens at once; the uncommitted-changes check fills in when git answers.
		const ask = askConfirmLive({
			title: `Hapus worktree ${spaceName(ws)}?`,
			body: 'Folder worktree ini akan dihapus dan space-nya ditutup.',
			detail: path,
			status: 'Memeriksa perubahan…',
			confirmLabel: 'Hapus worktree',
			danger: true,
			checkbox: { label: 'Paksa hapus (force)', checked: false }
		});
		api.gitDirty(path).then(
			(dirty) =>
				ask.update({
					status: undefined,
					warning: dirty ? 'Ada perubahan yang belum di-commit. Perubahan itu akan hilang.' : undefined
				}),
			(e) => ask.update({ status: undefined, warning: `Status git tidak bisa dibaca: ${api.errorText(e)}` })
		);
		const ok = await ask.answer;
		if (!ok) return;
		rememberNeighbour(ws.id);
		try {
			await api.herdrCall(s, 'worktree.remove', { workspace_id: ws.id, force: ok.checked });
		} catch (e) {
			focusAfterGone = null;
			throw e;
		}
	}

	function groupMenuAt(g: Group, at: { x: number; y: number }) {
		if (!session) return;
		const s = session;
		const first = g.main ?? g.worktrees[0];
		const colorIndex = g.key !== '' && first ? colorOf(colorMap, s, first) : null;
		const model = groupMenu(g, { collapsed: collapsedKeys.has(g.key), colorIndex });
		openMenu(model, at, (id) => {
			if (id === 'toggle') toggleCollapsed(s, g.key);
			else if (id.startsWith('color:')) setColor(`repo:${g.key}`, id.slice(6));
			else if (id === 'newWorktree' && first) {
				worktreeFrom = first.id;
				showWorktreeForm = true;
			}
		});
	}

	const spaceActions: SpaceActions = {
		select: (ws) => select(ws),
		menu: (ws, at) => spaceMenuAt(ws, at),
		startRename: (ws) => (renamingId = ws.id),
		cancelRename: () => (renamingId = null),
		toggleFavorite: (ws) => {
			if (session && view) {
				updatePrefs({ favoriteSpaces: toggleFavorite(favSpaces, session, ws, placeOf(view, ws), view) });
			}
		},
		commitRename: async (ws, value) => {
			const s = session;
			const v = s ? $views[s] : null;
			if (!s || !v || value.trim() === ws.label) {
				renamingId = null;
				return;
			}
			const params = renameParams('workspace', ws.id, value, { autoName: spaceAutoName(v, ws) });
			// Cleared with no known auto name, or no change: nothing to send.
			if (params.label === '' || params.label === ws.label) {
				renamingId = null;
				return;
			}
			await api.herdrCall(s, 'workspace.rename', params);
			renamingId = null;
		}
	};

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

	/** Opens the worktree form from the focused space. */
	export function openWorktreeForm() {
		worktreeFrom = null;
		showWorktreeForm = true;
	}

	export const createSpace = () => newSpace();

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

	// Which window edge the sidebar sits on; the handle is on the inner side.
	const { edge = 'left' }: { edge?: 'left' | 'right' } = $props();

	// Resize handle: pointer drag or arrow keys.
	let drag: { x: number; w: number } | null = null;

	function onHandleDown(e: PointerEvent) {
		drag = { x: e.clientX, w: width };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onHandleMove(e: PointerEvent) {
		if (drag) setSidebarWidth(clampWidth(drag.w + resizeDelta(edge, e.clientX - drag.x), windowWidth));
	}
	function onHandleUp() {
		drag = null;
	}
	function onHandleKey(e: KeyboardEvent) {
		const step = resizeDelta(edge, e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0);
		if (!step) return;
		e.preventDefault();
		setSidebarWidth(clampWidth(width + step, windowWidth));
	}
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside class="sidebar" class:right={edge === 'right'} style:width="{width}px" aria-label="Sidebar">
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

		<FavoritesList />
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
				<ul class="groups" aria-label="Space" tabindex="-1" bind:this={listEl}>
					{#each shown as group, index (group.key)}
						<SpaceGroup
							{group}
							{index}
							collapsed={!ignoreCollapse && collapsedKeys.has(group.key)}
							{describe}
							{activeId}
							{renamingId}
							onToggle={(key) => toggleCollapsed(session, key)}
							onMenu={groupMenuAt}
							{session}
							colors={colorMap}
							{favIds}
							{unseenIds}
							actions={spaceActions}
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
						onclick={() => {
							showWorktreeForm = !showWorktreeForm;
							worktreeFrom = null;
						}}
						aria-expanded={showWorktreeForm}
						disabled={!activeId}
					>
						<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
						Worktree
					</button>
				</div>
				{#if createError}<p class="error" role="alert">{createError}</p>{/if}
				{#if showWorktreeForm && formWorkspace}
					{#key formWorkspace}
						<WorktreeForm {session} workspaceId={formWorkspace} onDone={closeWorktreeForm} />
					{/key}
				{/if}
			{/if}
		{/if}

		<AgentList title="Agent butuh kamu" status="blocked" rows={$blockedAgents} onPick={jumpToAgent} />
		<AgentList title="Sedang jalan" status="working" rows={$workingAgents} onPick={jumpToAgent} />

		{#if $reminderForm}
			{#key $reminderForm.mode === 'edit' ? $reminderForm.id : 'new'}
				<ReminderForm
					id={$reminderForm.mode === 'edit' ? $reminderForm.id : null}
					onDone={() => reminderForm.set(null)}
				/>
			{/key}
		{/if}
		<RemindersList />
		<!-- Pengingat sits right under "Sedang jalan"; the queue entry closes the list. -->
		<button
			class="queue"
			class:on={$queuePanelOpen}
			aria-pressed={$queuePanelOpen}
			onclick={() => queuePanelOpen.update((o) => !o)}
		>
			<span>Antrian</span>
			{#if queuedCount($queue.tasks) > 0}
				<span class="badge">{queuedCount($queue.tasks)} antre</span>
			{:else if runningCount($queue.tasks) > 0}
				<span class="count">{runningCount($queue.tasks)} jalan</span>
			{/if}
			{#if $queue.paused}<span class="count">dijeda</span>{/if}
		</button>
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
	.sidebar.right {
		border-right: 0;
		border-left: 1px solid var(--line);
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
	.groups:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -2px;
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
	.queue {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 8px;
		width: 100%;
		margin-top: 12px;
		padding: 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		font-weight: 600;
		text-align: left;
		cursor: pointer;
	}
	.queue:hover,
	.queue.on {
		background: var(--tab-active);
	}
	.queue:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -2px;
	}
	.queue .badge {
		margin-left: auto;
		padding: 1px 7px;
		border-radius: 9px;
		background: var(--warn);
		color: #0b1410;
		font: 600 10.5px var(--mono);
	}
	.queue .count {
		margin-left: auto;
		color: var(--dim);
		font: 11px var(--mono);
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
	.sidebar.right .handle {
		right: auto;
		left: -3px;
	}
	.handle:hover,
	.handle:focus-visible {
		background: var(--working);
		opacity: 0.5;
		outline: 0;
	}
</style>
