<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Alert02Icon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { onMount } from 'svelte';
	import { gateUsage, usageItems } from '../lib/gates';
	import { memory, memoryLabel, memoryTooltip } from '../lib/memory';
	import { active, statuses, views } from '../lib/stores';
	import { uiZoom, zoomBy, zoomPercent } from '../lib/zoom';

	const TESTED_PROTOCOL = 19;

	let now = $state(Date.now());
	const items = $derived($gateUsage ? usageItems($gateUsage, now) : []);

	onMount(() => {
		let off: (() => void) | undefined;
		let gone = false;
		api.gateUsage().then((v) => gateUsage.set(v)).catch(() => {});
		api.onGateUsage((v) => {
			now = Date.now();
			gateUsage.set(v);
		}).then((u) => (gone ? u() : (off = u)));
		return () => {
			gone = true;
			off?.();
		};
	});

	const view = $derived($active ? $views[$active] : undefined);
	const st = $derived($active ? $statuses[$active] : undefined);

	const socketText = $derived.by(() => {
		switch (st?.status) {
			case 'running':
				return 'tersambung';
			case 'connecting':
				return 'menyambung…';
			case 'stopped':
				return 'berhenti';
			case 'error':
				return st.message ? `error: ${st.message}` : 'error';
			default:
				return '';
		}
	});

	const space = $derived(view?.workspaces.find((w) => w.id === view.focusedWorkspaceId));
	const focusedPane = $derived(view?.panes.find((p) => p.id === view.focusedPaneId));
	const checkout = $derived(space?.worktree?.checkoutPath ?? focusedPane?.cwd ?? null);
	const tab = $derived(view?.tabs.find((t) => t.id === view.focusedTabId));
	const paneNumber = $derived.by(() => {
		if (!view || !focusedPane) return null;
		const i = view.panes.filter((p) => p.tabId === focusedPane.tabId).indexOf(focusedPane);
		return i >= 0 ? i + 1 : null;
	});
</script>

<footer class="status ui-zoom">
	{#if $active}
		<span class="item strong">{$active}</span>
		<span class="item"><span class="dot {st?.status ?? 'stopped'}"></span>{socketText}</span>
		{#if checkout}
			<span class="item mono path">{checkout}</span>
		{/if}
		{#if tab}
			<span class="item mono">tab {tab.number}{paneNumber !== null ? ` · pane ${paneNumber} fokus` : ''}</span>
		{/if}
		<span class="spacer"></span>
		{#if view}
			{#if view.protocol !== TESTED_PROTOCOL}
				<span class="item warn">
					<HugeiconsIcon icon={Alert02Icon} size={16} strokeWidth={1.8} />
					herdr {view.version ?? '?'} · protocol {view.protocol} belum dites (dites: {TESTED_PROTOCOL})
				</span>
			{:else}
				<span class="item mono">herdr {view.version ?? '?'} · protocol {view.protocol}</span>
			{/if}
		{/if}
	{/if}
	{#if $uiZoom !== 1}
		<button class="item mono zoom" title="Reset zoom" aria-label="Zoom {zoomPercent($uiZoom)}%, klik untuk reset" onclick={() => zoomBy('ui', 'reset')}>
			{zoomPercent($uiZoom)}%
		</button>
	{/if}
	{#each items as it (it.text)}
		<span class="item mono" class:warn={it.full} title={it.title} role="status">{it.text}</span>
	{/each}
	{#if $memory}
		<!-- Hovering asks for per-session load every sample (see ui_state). -->
		<span
			class="item mono mem {$memory.level.toLowerCase()}"
			title={memoryTooltip($memory, $active)}
			role="status"
			onmouseenter={() => api.uiState('memoryTip', true)}
			onmouseleave={() => api.uiState('memoryTip', false)}
		>
			{memoryLabel($memory)}
		</span>
	{/if}
</footer>

<style>
	.status {
		display: flex;
		align-items: center;
		gap: 16px;
		height: 26px;
		padding: 0 12px;
		background: var(--chrome);
		border-top: 1px solid var(--line);
		color: var(--dim);
		font-size: 12px;
		flex-shrink: 0;
		white-space: nowrap;
		overflow: hidden;
	}
	.item {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.strong {
		color: var(--text);
		font-weight: 500;
	}
	.mono {
		font-family: var(--mono);
		font-size: 11px;
	}
	.path {
		min-width: 0;
		overflow: hidden;
		direction: rtl;
		text-align: left;
	}
	.spacer {
		flex: 1;
	}
	.warn {
		color: var(--warn);
	}
	.zoom {
		flex-shrink: 0;
		padding: 0 6px;
		border: 1px solid var(--line);
		border-radius: 4px;
		background: none;
		color: var(--text);
		cursor: pointer;
	}
	.zoom:hover {
		background: var(--line);
	}
	.mem {
		flex-shrink: 0;
	}
	.mem.ok {
		color: var(--ok);
	}
	.mem.tight {
		color: var(--warn);
	}
	.mem.low {
		color: var(--low);
	}
	.mem.critical {
		color: var(--crit);
		font-weight: 600;
	}
</style>
