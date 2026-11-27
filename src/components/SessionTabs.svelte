<script lang="ts">
	import { confirmStopSession } from '../lib/session-actions';
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		Cancel01Icon,
		Notification03Icon,
		PlusSignIcon,
		Settings01Icon,
		SidebarLeftIcon,
		SidebarRightIcon
	} from '@hugeicons/core-free-icons';
	import { toggleFavoriteSession } from '../lib/favorites';
	import { menuPoint, openMenu } from '../lib/menu-store';
	import { sessionTabMenu } from '../lib/menus';
	import { badgeText, inboxOpen, inboxUnread } from '../lib/inbox';
	import { loadNotificationCenter } from '../lib/lazy';
	import { toast } from '../lib/toast';
	import { viewportRect } from '../lib/uiscale';
	import type NotificationCenterT from './NotificationCenter.svelte';
	import { activeBlockedAgents } from '../lib/navigate';
	import {
		activate,
		active,
		closeTab,
		openTabs,
		panelOpen,
		prefs,
		seenMap,
		settingsOpen,
		sessions,
		setSidebarOpen,
		sidebarOpen,
		statuses,
		updatePrefs,
		views
	} from '../lib/stores';
	import { sidebarEdge } from '../lib/panels';
	import { hasUnseen, unseenText } from '../lib/seen';

	let { explorerShown, onToggleExplorer }: { explorerShown: boolean; onToggleExplorer: () => void } =
		$props();

	const STATUS_TEXT: Record<string, string> = {
		running: 'berjalan',
		stopped: 'berhenti',
		connecting: 'menyambung',
		error: 'gagal'
	};

	const right = $derived(sidebarEdge($prefs.mirrored) === 'right');

	let bellEl = $state<HTMLButtonElement | null>(null);
	let Center = $state.raw<typeof NotificationCenterT | null>(null);
	let anchor = $state<DOMRect | null>(null);

	// The panel's code and DOM exist only while it is open.
	$effect(() => {
		if (!$inboxOpen) {
			anchor = null;
			return;
		}
		anchor = bellEl ? viewportRect(bellEl) : null;
		loadNotificationCenter().then(
			(c) => (Center = c),
			() => {
				toast('Gagal memuat notifikasi');
				inboxOpen.set(false);
			}
		);
	});

	function closeCenter(refocus: boolean) {
		inboxOpen.set(false);
		if (refocus) bellEl?.focus();
	}

	let tabEls: HTMLButtonElement[] = $state([]);
	// Roving tabindex: the tab that takes Tab focus. Follows the active tab.
	let focusIdx = $state(0);

	$effect(() => {
		const i = $openTabs.indexOf($active ?? '');
		focusIdx = i >= 0 ? i : 0;
	});

	function spaceCount(name: string): number | null {
		return $views[name]?.workspaces.length ?? null;
	}

	function isRunning(name: string): boolean {
		const st = $statuses[name]?.status;
		if (st === 'running' || st === 'connecting') return true;
		return $sessions.find((s) => s.name === name)?.status === 'running';
	}

	function onContextMenu(e: MouseEvent, name: string) {
		e.preventDefault();
		const favorite = $prefs.favoriteSessions.some((f) => f.name === name);
		const model = sessionTabMenu(name, { running: isRunning(name), favorite });
		openMenu(model, menuPoint(e), (id) => {
			if (id === 'favorite' || id === 'unfavorite') {
				updatePrefs({ favoriteSessions: toggleFavoriteSession($prefs.favoriteSessions, name) });
			} else if (id === 'closeTab') closeTab(name);
			else if (id === 'stop') stop(name);
		});
	}

	const stop = confirmStopSession;

	async function moveFocus(i: number) {
		focusIdx = i;
		await tick();
		tabEls[i]?.focus();
	}

	function onKeydown(e: KeyboardEvent, i: number) {
		const n = $openTabs.length;
		let next: number | null = null;
		if (e.key === 'ArrowRight') next = (i + 1) % n;
		else if (e.key === 'ArrowLeft') next = (i - 1 + n) % n;
		else if (e.key === 'Home') next = 0;
		else if (e.key === 'End') next = n - 1;
		else if (e.key === 'Delete') {
			e.preventDefault();
			closeTab($openTabs[i]);
			return;
		}
		if (next === null) return;
		e.preventDefault();
		moveFocus(next);
	}
</script>

<nav class="bar ui-zoom">
	<button
		class="toggle icon-btn"
		class:right
		aria-expanded={$sidebarOpen}
		aria-controls={$sidebarOpen ? 'sidebar' : 'sidebar-strip'}
		aria-label={$sidebarOpen ? 'Tutup sidebar' : 'Buka sidebar'}
		title={$sidebarOpen ? 'Tutup sidebar' : 'Buka sidebar'}
		onclick={() => setSidebarOpen(!$sidebarOpen)}
	>
		<HugeiconsIcon icon={right ? SidebarRightIcon : SidebarLeftIcon} size={18} strokeWidth={1.8} />
	</button>
	<button
		bind:this={bellEl}
		data-inbox-bell
		class="toggle bell icon-btn"
		class:right
		aria-haspopup="dialog"
		aria-expanded={$inboxOpen}
		aria-label="Notifikasi ({$inboxUnread} belum dibaca)"
		title="Notifikasi"
		onclick={() => inboxOpen.update((o) => !o)}
	>
		<HugeiconsIcon icon={Notification03Icon} size={18} strokeWidth={1.8} />
		{#if $inboxUnread > 0}<span class="count-badge" aria-hidden="true">{badgeText($inboxUnread)}</span>{/if}
	</button>
	<div class="tabs" role="tablist" aria-label="Session">
		{#each $openTabs as name, i (name)}
			{@const st = $statuses[name]?.status ?? 'stopped'}
			{@const count = spaceCount(name)}
			{@const unseen = hasUnseen(name, $views[name]?.panes ?? [], $seenMap)}
			<div class="tab" class:active={name === $active}>
				<button
					bind:this={tabEls[i]}
					class="tab-main"
					role="tab"
					aria-selected={name === $active}
					tabindex={i === focusIdx ? 0 : -1}
					onclick={() => activate(name)}
					onkeydown={(e) => onKeydown(e, i)}
					oncontextmenu={(e) => onContextMenu(e, name)}
					title={unseen ? `${name} \u00b7 ${STATUS_TEXT[st] ?? st} \u00b7 belum dilihat` : name}
				>
					<span class="dot {st}" class:unseen aria-hidden="true"></span>
					<span class="name">{name}</span>
					<span class="sr-only">, {unseenText(STATUS_TEXT[st] ?? st, unseen)}</span>
					{#if count !== null}
						<span class="count" aria-hidden="true">{count}</span>
						<span class="sr-only">, {count} space</span>
					{/if}
				</button>
				<button
					class="close icon-btn"
					tabindex="-1"
					onclick={() => closeTab(name)}
					aria-label="Tutup {name}"
					title="Tutup tab"
				>
					<HugeiconsIcon icon={Cancel01Icon} size={16} strokeWidth={1.8} />
				</button>
			</div>
		{/each}
	</div>
	<button class="new" onclick={() => panelOpen.set(true)}>
		<HugeiconsIcon icon={PlusSignIcon} size={18} strokeWidth={1.8} />
		Session
	</button>
	<div class="end" class:mirrored={right}>
		{#if !$sidebarOpen && $activeBlockedAgents.length > 0}
			<button class="badge" onclick={() => setSidebarOpen(true)}>
				<span class="marker blocked" aria-hidden="true"></span>
				{$activeBlockedAgents.length} butuh kamu
			</button>
		{/if}
		<!-- Settings first, so the explorer toggle keeps the outer edge on the explorer's side. -->
		<button class="toggle icon-btn" aria-label="Pengaturan" title="Pengaturan" onclick={() => settingsOpen.set(true)}>
			<HugeiconsIcon icon={Settings01Icon} size={18} strokeWidth={1.8} />
		</button>
		<button
			class="toggle icon-btn"
			aria-expanded={explorerShown}
			aria-controls={explorerShown ? 'explorer' : undefined}
			aria-label={explorerShown ? 'Tutup panel file' : 'Buka panel file'}
			title={explorerShown ? 'Tutup panel file (Ctrl+Shift+E)' : 'Buka panel file (Ctrl+Shift+E)'}
			onclick={onToggleExplorer}
		>
			<HugeiconsIcon icon={right ? SidebarLeftIcon : SidebarRightIcon} size={18} strokeWidth={1.8} />
		</button>
	</div>
</nav>
{#if $inboxOpen && Center && anchor}
	<Center {anchor} {right} onClose={closeCenter} />
{/if}

<style>
	.bar {
		display: flex;
		align-items: stretch;
		height: 38px;
		padding: 0 8px;
		background: var(--chrome);
		border-bottom: 1px solid var(--line);
		overflow-x: auto;
		scrollbar-width: none;
		flex-shrink: 0;
	}
	.tabs {
		display: flex;
		align-items: stretch;
		gap: 2px;
	}
	.tab {
		display: flex;
		align-items: center;
		margin-top: 6px;
		border-radius: 6px 6px 0 0;
		color: var(--dim);
	}
	.tab:hover {
		color: var(--text);
	}
	.tab.active {
		background: var(--tab-active);
		color: var(--text);
	}
	.tab-main {
		display: flex;
		align-items: center;
		gap: 8px;
		height: 100%;
		padding: 0 4px 0 12px;
		background: none;
		border: 0;
		border-radius: 6px 0 0 0;
		color: inherit;
		font: inherit;
		font-weight: 500;
		cursor: pointer;
		white-space: nowrap;
	}
	.tab-main:focus-visible {
		outline-offset: -2px;
	}
	.count {
		font-family: var(--mono);
		font-size: 11px;
		color: var(--dim);
	}
	.close {
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		margin-right: 6px;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.close:hover {
		background: var(--line);
		color: var(--text);
	}
	.new {
		display: flex;
		align-items: center;
		gap: 4px;
		margin: 6px 0 0 6px;
		padding: 0 10px;
		border: 0;
		border-radius: 6px 6px 0 0;
		background: none;
		color: var(--dim);
		font: inherit;
		font-weight: 500;
		cursor: pointer;
		white-space: nowrap;
	}
	.toggle {
		display: grid;
		place-items: center;
		align-self: center;
		width: 28px;
		height: 28px;
		margin-right: 6px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		cursor: pointer;
		flex-shrink: 0;
	}
	.toggle:hover {
		color: var(--text);
		background: var(--line);
	}
	/* Mirrored: the toggle sits at the far end, on the sidebar's side. */
	.toggle.right {
		order: 2;
		margin: 0;
	}
	/* The bell sits next to the sidebar toggle, on the same side. */
	.toggle.bell {
		position: relative;
		margin-right: 2px;
	}
	.toggle.bell.right {
		order: 1;
		margin: 0 2px 0 auto;
	}
	.count-badge {
		position: absolute;
		top: -2px;
		right: -4px;
		min-width: 16px;
		padding: 0 4px;
		border-radius: 999px;
		background: var(--danger);
		color: var(--on-danger);
		font-size: 10px;
		font-weight: 700;
		line-height: 16px;
		text-align: center;
	}
	.end {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-left: auto;
		padding-left: 6px;
		flex-shrink: 0;
	}
	/* Mirrored: the explorer toggle leads, on the explorer's side. */
	.end.mirrored {
		order: -1;
		flex-direction: row-reverse;
		margin-left: 0;
		padding-left: 0;
		padding-right: 6px;
	}
	.end .toggle {
		margin-right: 0;
	}
	.badge {
		display: flex;
		align-items: center;
		gap: 6px;
		align-self: center;
		padding: 2px 10px;
		border: 1px solid var(--warn);
		border-radius: 999px;
		background: none;
		color: var(--warn);
		font: inherit;
		font-size: 12px;
		font-weight: 600;
		white-space: nowrap;
		cursor: pointer;
		flex-shrink: 0;
	}
	.new:hover {
		color: var(--text);
		background: var(--line);
	}
</style>
