<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import type { UnlistenFn } from '@tauri-apps/api/event';
	import * as api from './lib/api';
	import { matchShortcut, type Action } from './lib/shortcuts';
	import {
		activate,
		active,
		closeTab,
		openTab,
		openTabs,
		panelOpen,
		ptySizes,
		flushPersist,
		restore,
		setSidebarOpen,
		setStatus,
		sidebarOpen,
		stepTab,
		views
	} from './lib/stores';
	import { blockedAgents, jumpToAgent, lastJump, workingAgents } from './lib/navigate';
	import { nextBlockedAgent } from './lib/sidebar';
	import Sidebar from './components/Sidebar.svelte';
	import HerdrTabBar from './components/HerdrTabBar.svelte';
	import SessionTabs from './components/SessionTabs.svelte';
	import NewSessionPanel from './components/NewSessionPanel.svelte';
	import TerminalHost from './components/TerminalHost.svelte';
	import StatusBar from './components/StatusBar.svelte';
	import ErrorScreen from './components/ErrorScreen.svelte';

	const platform = navigator.platform.startsWith('Mac') ? 'mac' : 'other';

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let loadError = $state('');
	// Tabs that were visible at least once. Their terminal stays mounted.
	let shown = $state<string[]>([]);
	let unlisten: UnlistenFn[] = [];

	let sidebar = $state<ReturnType<typeof Sidebar> | null>(null);
	const activeView = $derived($active ? ($views[$active] ?? null) : null);

	const showPanel = $derived(phase === 'ready' && ($panelOpen || $openTabs.length === 0));

	$effect(() => {
		const name = $active;
		if (name && !shown.includes(name)) shown = [...shown, name];
	});

	$effect(() => {
		const tabs = $openTabs;
		if (shown.some((n) => !tabs.includes(n))) shown = shown.filter((n) => tabs.includes(n));
	});

	async function load() {
		phase = 'loading';
		try {
			const [p, list] = await Promise.all([api.loadPersisted(), api.listSessions()]);
			restore(p, list);
			phase = 'ready';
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
				views.update((m) => ({ ...m, [name]: view }));
				ptySizes.update((m) => ({ ...m, [name]: ptySize }));
			}),
			api.onSessionStatus(({ name, status, message }) => {
				if ($openTabs.includes(name)) setStatus(name, { status, message });
			}),
			api.onFocusTarget(({ name }) => openTab(name))
		]);
		await load();
	});

	// Close (to tray), reload or quit: write a pending debounced save.
	function onHide() {
		if (document.visibilityState === 'hidden') flushPersist();
	}

	onDestroy(() => {
		flushPersist();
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
			case 'search':
				openSearch();
				break;
			case 'nextWaiting': {
				const row = nextBlockedAgent($blockedAgents, $lastJump ?? currentPane());
				if (row) jumpToAgent(row);
				break;
			}
		}
	}

	/** Focused pane of the active session, the starting point for Ctrl+Shift+A. */
	function currentPane() {
		const pane = activeView?.focusedPaneId;
		return $active && pane ? { session: $active, paneId: pane } : null;
	}

	async function openSearch() {
		if (!$sidebarOpen) setSidebarOpen(true);
		await tick();
		sidebar?.focusSearch();
	}

	function onKeydown(e: KeyboardEvent) {
		if (phase !== 'ready') return;
		const action = matchShortcut(e, platform);
		if (!action) return;
		e.preventDefault();
		e.stopPropagation();
		run(action);
	}
</script>

<svelte:window onkeydown={onKeydown} onbeforeunload={flushPersist} onpagehide={flushPersist} />
<svelte:document onvisibilitychange={onHide} />

{#if phase === 'error'}
	<ErrorScreen message={loadError} onRetry={load} />
{:else}
	<div class="app">
		<SessionTabs />
		<div class="body">
			{#if $sidebarOpen}
				<div id="sidebar" class="sidebar-wrap">
					<Sidebar bind:this={sidebar} />
				</div>
			{:else}
				<button
					id="sidebar-strip"
					class="strip"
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
			<main class="main">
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
				</div>
			</main>
		</div>
		<StatusBar />
	</div>
{/if}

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
		min-width: 0;
	}
	.terminals {
		position: relative;
		flex: 1;
		min-height: 0;
	}
</style>
