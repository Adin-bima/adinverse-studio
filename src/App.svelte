<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { get } from 'svelte/store';
	import type { UnlistenFn } from '@tauri-apps/api/event';
	import * as api from './lib/api';
	import { applyBranchChange } from './lib/branches';
	import { refreshColors } from './lib/colors';
	import { autoOpenSessions, pruneFavorites, refreshLabels } from './lib/favorites';
	import { loadMemory, memory } from './lib/memory';
	import { addPending, pendingLimits, removePending } from './lib/limits';
	import { loadReminders, openReminderForm, reminderPaletteCommands, reminders } from './lib/reminders';
	import { openQueueForm, queue, queueCommands, queuePanelOpen } from './lib/queue';
	import { matchShortcut, type Action } from './lib/shortcuts';
	import {
		activate,
		active,
		clampPanel,
		closeTab,
		explorerOpen,
		openTab,
		openTabs,
		panelOpen,
		ptySizes,
		flushPersist,
		restore,
		sessions,
		seenMap,
		updatePrefs,
		prefs,
		setSidebarOpen,
		setExplorerOpen,
		setStatus,
		setViewerLayout,
		setViewerWidth,
		sidebarOpen,
		sidebarWidth,
		TREE_MIN,
		stepTab,
		toggleMirror,
		viewer,
		VIEWER_MIN,
		viewerWidth,
		views
	} from './lib/stores';
	import { blockedAgents, jumpToAgent, lastJump, openViews, workingAgents } from './lib/navigate';
	import {
		agentOrder,
		baseline,
		isUnseen,
		markSeen,
		jumpStale,
		navigateAgent,
		paneKey,
		prune,
		settleLate,
		visiblePanes
	} from './lib/seen';
	import { panelSlot, sidebarEdge, type PanelId } from './lib/panels';
	import { activeSpace, dirChanged, keyResize, startDrag } from './lib/explorer';
	import { openFile } from './lib/viewer-state';
	import { toast } from './lib/toast';
	import { trackViewFocus } from './lib/last-pane';
	import { clampWidth, nextBlockedAgent } from './lib/sidebar';
	import Sidebar from './components/Sidebar.svelte';
	import HerdrTabBar from './components/HerdrTabBar.svelte';
	import SessionTabs from './components/SessionTabs.svelte';
	import NewSessionPanel from './components/NewSessionPanel.svelte';
	import TerminalHost from './components/TerminalHost.svelte';
	import LimitDialog from './components/LimitDialog.svelte';
	import StatusBar from './components/StatusBar.svelte';
	import QueuePanel from './components/QueuePanel.svelte';
	import ErrorScreen from './components/ErrorScreen.svelte';
	import ContextMenu from './components/ContextMenu.svelte';
	import ConfirmDialog from './components/ConfirmDialog.svelte';
	import Toast from './components/Toast.svelte';
	import type CommandPaletteType from './components/CommandPalette.svelte';
	import { buildItems } from './lib/palette';
	import { paletteHandlers } from './lib/palette-actions';
	import { explorerItems } from './lib/palette-explorer';
	import { confirmRequest, menu } from './lib/menu-store';
	// The explorer, viewer (CodeMirror), file search and mention popover load on first use.
	import type ExplorerPanelT from './components/ExplorerPanel.svelte';
	import type FileSearchT from './components/FileSearch.svelte';
	import type ViewerAreaT from './components/ViewerArea.svelte';
	import type MentionPopoverT from './components/MentionPopover.svelte';
	import { loadMentionUi, mentionDraft } from './lib/send';
	import {
		loadCommandPalette,
		loadExplorerPanel,
		loadFileSearch,
		loadMentionPopover,
		loadViewerArea
	} from './lib/lazy';

	const platform = navigator.platform.startsWith('Mac') ? 'mac' : 'other';

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let loadError = $state('');
	// Tabs that were visible at least once. Their terminal stays mounted.
	let shown = $state<string[]>([]);
	let unlisten: UnlistenFn[] = [];

	let sidebar = $state<ReturnType<typeof Sidebar> | null>(null);
	const activeView = $derived($active ? ($views[$active] ?? null) : null);

	const mirrored = $derived($prefs.mirrored);
	const edge = $derived(sidebarEdge(mirrored));

	const showPanel = $derived(phase === 'ready' && ($panelOpen || $openTabs.length === 0));

	// Left to right: sidebar · terminal · viewer · tree; mirrored: tree · viewer · terminal · sidebar.
	const ord = (id: PanelId) => panelSlot(mirrored, id);
	/** Side of a right-hand panel that faces the terminal, where its resize handle goes. */
	const inner = (id: PanelId): 'left' | 'right' => (ord(id) > ord('terminal') ? 'left' : 'right');

	let ExplorerPanel = $state.raw<typeof ExplorerPanelT | null>(null);
	let FileSearch = $state.raw<typeof FileSearchT | null>(null);
	let ViewerArea = $state.raw<typeof ViewerAreaT | null>(null);
	let MentionPopover = $state.raw<typeof MentionPopoverT | null>(null);
	const loadExplorer = () => loadExplorerPanel().then((c) => (ExplorerPanel = c));
	/** The chunk could not load; the next use tries again. */
	function lazyFailed(e: unknown) {
		toast(`Gagal memuat modul: ${api.errorText(e)}`);
	}

	let explorer = $state<ReturnType<typeof ExplorerPanelT> | null>(null);
	let searchOpen = $state(false);
	let windowWidth = $state(0);
	const space = $derived(activeSpace(activeView));
	// Narrow window: the viewer goes first, then the tree; the terminal keeps TERM_MIN.
	const TERM_MIN = 200;
	const room = $derived(
		(windowWidth || 1400) - ($sidebarOpen ? clampWidth($sidebarWidth, windowWidth) : 22) - TERM_MIN
	);
	const treeFits = $derived(room >= TREE_MIN);
	const showTree = $derived($explorerOpen && treeFits);
	const showViewer = $derived(showTree && $viewer.groups.length > 0 && room >= TREE_MIN + VIEWER_MIN);
	const viewerMax = $derived(Math.max(VIEWER_MIN, Math.floor((windowWidth || 1400) * 0.6)));
	const viewerW = $derived(clampPanel($viewerWidth, VIEWER_MIN, viewerMax, 520));
	const resizeViewer = (w: number) => setViewerWidth(clampPanel(w, VIEWER_MIN, viewerMax, 520));
	const watchFiles = $derived(
		space
			? $viewer.groups.flatMap((g) => g.tabs.filter((t) => t.root === space.root).map((t) => t.rel))
			: []
	);
	const viewGroup = $derived($viewer.groups[$viewer.lastGroup] ?? $viewer.groups[0] ?? null);
	const viewTab = $derived(viewGroup ? (viewGroup.tabs[viewGroup.active] ?? null) : null);

	function openInViewer(root: string, rel: string) {
		viewer.update((s) => openFile(s, root, rel));
		if (!$explorerOpen) setExplorerOpen(true);
		if (!treeFits) toast('Jendela terlalu sempit untuk panel file');
	}

	/** Focus the visible terminal (xterm's input textarea). */
	function focusTerminal() {
		document.querySelector<HTMLElement>('.terminals .host:not([hidden]) .xterm-helper-textarea')?.focus();
	}

	async function toggleExplorer() {
		if (!treeFits) {
			toast('Jendela terlalu sempit untuk panel file');
			return;
		}
		const open = !$explorerOpen;
		const a = document.activeElement;
		const inside = !!a && !!(document.getElementById('explorer')?.contains(a) || a.closest('.viewer'));
		setExplorerOpen(open);
		if (open) await loadExplorer().catch(() => {});
		await tick();
		if (open) explorer?.focus();
		else if (inside) focusTerminal();
	}

	$effect(() => {
		if (showTree) loadExplorer().catch(lazyFailed);
	});
	$effect(() => {
		if (showViewer) loadViewerArea().then((c) => (ViewerArea = c), lazyFailed);
	});
	$effect(() => {
		if (searchOpen) loadFileSearch().then((c) => (FileSearch = c), lazyFailed);
	});
	$effect(() => {
		if ($mentionDraft) loadMentionUi(loadMentionPopover).then((c) => (MentionPopover = c), lazyFailed);
	});

	function toggleFileSearch() {
		if (searchOpen) searchOpen = false;
		else if (space) searchOpen = true;
		else toast('Space ini belum punya folder');
	}

	$effect(() => {
		const name = $active;
		if (name && !shown.includes(name)) shown = [...shown, name];
	});

	$effect(() => {
		const tabs = $openTabs;
		if (shown.some((n) => !tabs.includes(n))) shown = shown.filter((n) => tabs.includes(n));
	});

	const baselined = new Set<string>();
	// Late agent panes whose first counter may still be stale (see settleLate).
	const lateSeen = new Set<string>();
	// Agents already present at start (or first seen later) are not "unseen".
	$effect(() => {
		if (phase !== 'ready') return;
		const cur = get(seenMap);
		const list = $openViews;
		let next = settleLate(list, cur, lateSeen);
		next = baseline(list, next, (n) => !baselined.has(n), (s, id) => lateSeen.add(paneKey(s, id)));
		next = prune(list, next);
		list.forEach((v) => baselined.add(v.name));
		if (next !== cur) updatePrefs({ seen: next });
	});

	// A manual focus change ends the "continue from last jump" memory.
	$effect(() => {
		const name = $active;
		const pane = activeView?.focusedPaneId;
		const jump = get(lastJump);
		if (!jump) return;
		const focus = name && pane ? { session: name, paneId: pane } : null;
		if (jumpStale(jump, focus, Date.now())) lastJump.set(null);
	});

	// A pane in view for 1 s without a break counts as seen.
	let windowFocused = $state(typeof document === 'undefined' ? true : document.hasFocus());
	const seenTimers = new Map<string, ReturnType<typeof setTimeout>>();
	const SEEN_AFTER_MS = 1000;

	$effect(() => {
		const name = $active;
		const view = activeView;
		const want = new Set<string>();
		if (phase === 'ready' && name && view && !showPanel && !$confirmRequest && !$menu && !paletteOpen) {
			for (const id of visiblePanes(view, true, windowFocused)) {
				const pane = view.panes.find((p) => p.id === id);
				if (pane && isUnseen(pane, $seenMap[name]?.[id])) want.add(`${name}\u0000${id}`);
			}
		}
		for (const [key, t] of seenTimers) {
			if (!want.has(key)) {
				clearTimeout(t);
				seenTimers.delete(key);
			}
		}
		for (const key of want) {
			if (seenTimers.has(key)) continue;
			const [session, id] = key.split('\u0000');
			seenTimers.set(
				key,
				setTimeout(() => {
					seenTimers.delete(key);
					const pane = get(views)[session]?.panes.find((p) => p.id === id);
					if (pane) updatePrefs({ seen: markSeen(get(seenMap), session, pane) });
				}, SEEN_AFTER_MS)
			);
		}
	});

	// Favourite sessions flagged "open at start" join the restored tabs.
	function openAutoSessions() {
		const p = get(prefs);
		const extra = autoOpenSessions(p.favoriteSessions, get(sessions), get(openTabs));
		if (extra.length === 0) return;
		const keep = get(active);
		extra.forEach((n) => openTab(n));
		activate(keep ?? extra[0]);
	}

	// A favourite whose space was closed (or whose checkout changed) is dropped, a
	// renamed one is relabelled. Plain spaces in another folder are only hidden.
	$effect(() => {
		const v = $views;
		if (phase !== 'ready') return;
		const p = get(prefs);
		const cur = p.favoriteSpaces;
		const next = refreshLabels(pruneFavorites(cur, v), v);
		if (next !== cur) updatePrefs({ favoriteSpaces: next });
		const colorPrefs = { colors: p.colors, colorPaths: p.colorPaths ?? {} };
		const colors = refreshColors(colorPrefs, v);
		if (colors !== colorPrefs) updatePrefs(colors);
	});

	async function load() {
		phase = 'loading';
		try {
			const [p, list] = await Promise.all([api.loadPersisted(), api.listSessions()]);
			restore(p, list);
			phase = 'ready';
			openAutoSessions();
		} catch (e) {
			loadError = api.errorText(e);
			phase = 'error';
		}
	}

	onMount(async () => {
		// Listen before anything attaches so no view or status is missed.
		unlisten = await Promise.all([
			// Late events for a closed tab are dropped.
			api.onSessionView(({ name, view, ptySize }) => {
				if (!$openTabs.includes(name)) return;
				trackViewFocus(view, document.hasFocus());
				views.update((m) => ({ ...m, [name]: view }));
				ptySizes.update((m) => ({ ...m, [name]: ptySize }));
			}),
			api.onSessionStatus(({ name, status, message }) => {
				if ($openTabs.includes(name)) setStatus(name, { status, message });
			}),
			api.onFocusTarget(({ name }) => openTab(name)),
			api.onMirrorLayout(toggleMirror),
			api.onBranchChanged(({ path, branch }) => applyBranchChange(path, branch)),
			api.onDirChanged(dirChanged),
			api.onRemindersChanged((list) => reminders.set(list)),
			api.onMemorySample((s) => memory.set(s)),
			api.onLimitReached((e) => pendingLimits.update((l) => addPending(l, e))),
			api.onLimitCleared((id) => pendingLimits.update((l) => removePending(l, id))),
			api.onQueueChanged((q) => queue.set(q))
		]);
		api.uiState('visible', document.visibilityState !== 'hidden');
		api.queueList().then((q) => queue.set(q)).catch(() => {});
		loadReminders().catch(() => {});
		loadMemory().catch(() => {});
		await load();
	});

	// Close (to tray), reload or quit: write a pending debounced save.
	function onHide() {
		const hidden = document.visibilityState === 'hidden';
		if (hidden) flushPersist();
		api.uiState('visible', !hidden);
		// While hidden the backend sends only big memory changes: catch up on return.
		if (!hidden) loadMemory().catch(() => {});
	}

	onDestroy(() => {
		flushPersist();
		seenTimers.forEach((t) => clearTimeout(t));
		unlisten.forEach((u) => u());
	});

	function run(action: Action) {
		switch (action.kind) {
			case 'newSession':
				panelOpen.set(true);
				break;
			case 'closeTab':
				if ($active) closeTab($active);
				break;
			case 'gotoTab': {
				const name = $openTabs[action.index];
				if (name) activate(name);
				break;
			}
			case 'nextTab':
				stepTab(1);
				break;
			case 'prevTab':
				stepTab(-1);
				break;
			case 'toggleSidebar':
				setSidebarOpen(!$sidebarOpen);
				break;
			case 'palette':
				openPalette();
				break;
			case 'mirrorLayout':
				toggleMirror();
				break;
			case 'search':
				openSearch();
				break;
			case 'nextAgent':
				stepAgents(1);
				break;
			case 'prevAgent':
				stepAgents(-1);
				break;
			case 'toggleExplorer':
				toggleExplorer();
				break;
			case 'fileSearch':
				toggleFileSearch();
				break;
			case 'nextWaiting': {
				const row = nextBlockedAgent($blockedAgents, $lastJump ?? currentPane());
				if (row) jumpToAgent(row);
				break;
			}
		}
	}

	function stepAgents(delta: 1 | -1) {
		const order = agentOrder($openViews, $seenMap);
		const ref = navigateAgent(order, $lastJump ?? currentPane(), delta);
		if (ref) jumpToAgent(ref);
	}

	/** Focused pane of the active session, the starting point for Ctrl+Shift+A. */
	function currentPane() {
		const pane = activeView?.focusedPaneId;
		return $active && pane ? { session: $active, paneId: pane } : null;
	}

	let paletteOpen = $state(false);
	// Loaded on first open; it is not needed for the first paint.
	let CommandPalette = $state<typeof CommandPaletteType | null>(null);
	function openPalette() {
		if (CommandPalette) {
			paletteOpen = true;
			return;
		}
		loadCommandPalette().then(
			(c) => {
				CommandPalette = c;
				paletteOpen = true;
			},
			lazyFailed
		);
	}
	const handlers = paletteHandlers({
		newSpace: () => withSidebar((s) => s.createSpace()),
		newWorktree: () => withSidebar((s) => s.openWorktreeForm())
	});
	function addToQueue(session: string | null, workspaceId: string | null) {
		const view = session ? ($views[session] ?? null) : null;
		if (!openQueueForm(view, workspaceId)) toast('Buka space dulu: task memakai session dan folder space itu');
	}
	function createReminder() {
		if (!$sidebarOpen) setSidebarOpen(true);
		openReminderForm();
	}
	const paletteExtra = $derived([
		...explorerItems(
			{ hasSpace: !!space, explorerShown: showTree, viewer: $viewer },
			{ fileSearch: toggleFileSearch, toggleExplorer, updateViewer: setViewerLayout }
		),
		...reminderPaletteCommands({ create: createReminder }),
		...queueCommands($queue.paused, {
			openPanel: () => queuePanelOpen.set(true),
			openForm: () => addToQueue($active, $active ? ($views[$active]?.focusedWorkspaceId ?? null) : null),
			setPaused: (paused) => api.queuePause(paused).catch((e) => toast(api.errorText(e)))
		})
	]);
	const paletteItems = $derived(
		paletteOpen
			? buildItems({
					views: $openViews,
					active: $active,
					layouts: $prefs.layouts,
					handlers,
					extra: paletteExtra
				})
			: []
	);

	async function withSidebar(fn: (s: NonNullable<typeof sidebar>) => void) {
		if (!$sidebarOpen) setSidebarOpen(true);
		await tick();
		if (sidebar) fn(sidebar);
	}

	async function openSearch() {
		if (!$sidebarOpen) setSidebarOpen(true);
		await tick();
		sidebar?.focusSearch();
	}

	function answerConfirm(r: { checked: boolean } | null) {
		$confirmRequest?.resolve(r);
		confirmRequest.set(null);
	}

	function onKeydown(e: KeyboardEvent) {
		if (phase !== 'ready' || $confirmRequest || $menu) return;
		const action = matchShortcut(e, platform);
		if (paletteOpen) {
			if (action?.kind === 'palette') {
				e.preventDefault();
				e.stopPropagation();
				paletteOpen = false;
			}
			return;
		}
		if (!action) return;
		e.preventDefault();
		e.stopPropagation();
		run(action);
	}
</script>

<svelte:window
	bind:innerWidth={windowWidth}
	onkeydown={onKeydown}
	onfocus={() => (windowFocused = true)}
	onblur={() => (windowFocused = false)}
	onbeforeunload={flushPersist}
	onpagehide={flushPersist}
/>
<svelte:document onvisibilitychange={onHide} />

{#if phase === 'error'}
	<ErrorScreen message={loadError} onRetry={load} />
{:else}
	<div class="app">
		<SessionTabs explorerShown={showTree} onToggleExplorer={toggleExplorer} />
		<div class="body">
			{#if $sidebarOpen}
				<div id="sidebar" class="sidebar-wrap" style:order={panelSlot(mirrored, 'sidebar')}>
					<Sidebar bind:this={sidebar} {edge} />
				</div>
			{:else}
				<button
					id="sidebar-strip"
					class="strip"
					class:right={edge === 'right'}
					style:order={panelSlot(mirrored, 'sidebar')}
					aria-label="Buka sidebar ({$blockedAgents.length} butuh kamu, {$workingAgents.length} jalan)"
					title="Buka sidebar"
					onclick={() => setSidebarOpen(true)}
				>
					{#each $blockedAgents as a (`${a.session}/${a.paneId}`)}
						<span class="marker blocked" aria-hidden="true"></span>
					{/each}
					{#each $workingAgents as a (`${a.session}/${a.paneId}`)}
						<span class="marker working" aria-hidden="true"></span>
					{/each}
				</button>
			{/if}
			<!-- Fixed DOM order; only CSS order moves panels, so the terminal is never remounted. -->
			<main class="main" style:order={panelSlot(mirrored, 'terminal')}>
				{#if $active && activeView}
					<HerdrTabBar session={$active} view={activeView} />
				{/if}
				<div class="terminals">
					{#each $openTabs as name (name)}
						{#if shown.includes(name)}
							<TerminalHost {name} visible={name === $active} />
						{/if}
					{/each}
					{#if showPanel}
						<NewSessionPanel />
					{/if}
					{#if $queuePanelOpen && phase === 'ready'}
						<QueuePanel />
					{/if}
				</div>
			</main>
			{#if showViewer && viewGroup && viewTab}
				<section
					class="viewer edge-{inner('viewer')}"
					style:order={panelSlot(mirrored, 'viewer')}
					style:width="{viewerW}px"
					aria-label="Penampil file"
				>
					{#if ViewerArea}
						<ViewerArea />
					{/if}
					<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
					<div
						class="vhandle {inner('viewer')}"
						role="separator"
						aria-orientation="vertical"
						aria-label="Lebar penampil file"
						aria-valuemin={VIEWER_MIN}
						aria-valuemax={viewerMax}
						aria-valuenow={viewerW}
						tabindex="0"
						onpointerdown={(e) => startDrag(e, viewerW, inner('viewer'), resizeViewer)}
						onkeydown={(e) => keyResize(e, viewerW, inner('viewer'), resizeViewer)}
					></div>
				</section>
			{/if}
			{#if showTree}
				<div class="explorer-slot" style:order={panelSlot(mirrored, 'tree')}>
					{#if ExplorerPanel}
						<ExplorerPanel
							bind:this={explorer}
							target={space}
							edge={inner('tree')}
							{watchFiles}
							onOpen={openInViewer}
							onSearch={toggleFileSearch}
						/>
					{/if}
				</div>
			{/if}
		</div>
		<StatusBar />
	</div>
	<ContextMenu />
	{#if paletteOpen && CommandPalette}
		<CommandPalette items={paletteItems} onClose={() => (paletteOpen = false)} />
	{/if}
	{#if $confirmRequest}
		{@const req = $confirmRequest}
		<ConfirmDialog
			title={req.title}
			body={req.body}
			detail={req.detail}
			warning={req.warning}
			status={req.status}
			confirmLabel={req.confirmLabel}
			danger={req.danger}
			checkbox={req.checkbox}
			onConfirm={(checked) => answerConfirm({ checked })}
			onCancel={() => answerConfirm(null)}
		/>
	{/if}
	{#if searchOpen && space && FileSearch}
		<!-- A new root (space switch) remounts the search, so a pick never joins another root. -->
		{#key space.root}
			{@const root = space.root}
			<FileSearch
				{root}
				title={space.title}
				onClose={() => (searchOpen = false)}
				onPick={(rel) => {
					searchOpen = false;
					openInViewer(root, rel);
				}}
			/>
		{/key}
	{/if}
	{#if $mentionDraft && MentionPopover}
		<MentionPopover draft={$mentionDraft} />
	{/if}
	{#if $pendingLimits.length > 0}
		<LimitDialog />
	{/if}
{/if}
<Toast />

<style>
	.app {
		display: flex;
		flex-direction: column;
		height: 100%;
	}
	.body {
		display: flex;
		flex: 1;
		min-height: 0;
		overflow: hidden;
	}
	.sidebar-wrap {
		display: flex;
		min-height: 0;
	}
	.strip {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 6px;
		width: 22px;
		flex-shrink: 0;
		padding: 10px 0;
		border: 0;
		border-right: 1px solid var(--line);
		background: var(--chrome);
		overflow: hidden;
		cursor: pointer;
	}
	.strip.right {
		border-right: 0;
		border-left: 1px solid var(--line);
	}
	.strip:hover {
		background: var(--line);
	}
	.strip:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -2px;
	}
	.main {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 200px;
	}
	.explorer-slot {
		display: flex;
		min-height: 0;
	}
	.viewer {
		position: relative;
		display: flex;
		flex-direction: column;
		flex: 0 1 auto;
		min-width: 280px;
		min-height: 0;
		background: var(--bg);
	}
	.viewer.edge-left {
		border-left: 1px solid var(--line);
	}
	.viewer.edge-right {
		border-right: 1px solid var(--line);
	}
	.vhandle {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		z-index: 1;
		touch-action: none;
	}
	.vhandle.left {
		left: -3px;
	}
	.vhandle.right {
		right: -3px;
	}
	.vhandle:hover,
	.vhandle:focus-visible {
		background: var(--working);
		opacity: 0.5;
		outline: 0;
	}
	.terminals {
		position: relative;
		flex: 1;
		min-height: 0;
	}
</style>
