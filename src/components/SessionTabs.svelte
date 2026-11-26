<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Cancel01Icon, PlusSignIcon, SidebarLeftIcon } from '@hugeicons/core-free-icons';
	import { blockedAgents } from '../lib/navigate';
	import {
		activate,
		active,
		closeTab,
		openTabs,
		panelOpen,
		setSidebarOpen,
		sidebarOpen,
		statuses,
		views
	} from '../lib/stores';

	const STATUS_TEXT: Record<string, string> = {
		running: 'berjalan',
		stopped: 'berhenti',
		connecting: 'menyambung',
		error: 'gagal'
	};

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

<nav class="bar">
	<button
		class="toggle"
		aria-expanded={$sidebarOpen}
		aria-controls={$sidebarOpen ? 'sidebar' : 'sidebar-strip'}
		aria-label={$sidebarOpen ? 'Tutup sidebar' : 'Buka sidebar'}
		title={$sidebarOpen ? 'Tutup sidebar' : 'Buka sidebar'}
		onclick={() => setSidebarOpen(!$sidebarOpen)}
	>
		<HugeiconsIcon icon={SidebarLeftIcon} size={18} strokeWidth={1.8} />
	</button>
	<div class="tabs" role="tablist" aria-label="Session">
		{#each $openTabs as name, i (name)}
			{@const st = $statuses[name]?.status ?? 'stopped'}
			{@const count = spaceCount(name)}
			<div class="tab" class:active={name === $active}>
				<button
					bind:this={tabEls[i]}
					class="tab-main"
					role="tab"
					aria-selected={name === $active}
					tabindex={i === focusIdx ? 0 : -1}
					onclick={() => activate(name)}
					onkeydown={(e) => onKeydown(e, i)}
					title={name}
				>
					<span class="dot {st}" aria-hidden="true"></span>
					<span class="name">{name}</span>
					<span class="sr-only">, {STATUS_TEXT[st] ?? st}</span>
					{#if count !== null}
						<span class="count" aria-hidden="true">{count}</span>
						<span class="sr-only">, {count} space</span>
					{/if}
				</button>
				<button
					class="close"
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
	{#if !$sidebarOpen && $blockedAgents.length > 0}
		<button class="badge" onclick={() => setSidebarOpen(true)}>
			<span class="marker blocked" aria-hidden="true"></span>
			{$blockedAgents.length} butuh kamu
		</button>
	{/if}
</nav>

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
	.badge {
		display: flex;
		align-items: center;
		gap: 6px;
		align-self: center;
		margin-left: auto;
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
