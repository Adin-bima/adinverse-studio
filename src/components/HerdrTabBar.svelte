<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { statusMarker, tabStatus } from '../lib/sidebar';
	import type { SessionView } from '../lib/types';

	let { session, view }: { session: string; view: SessionView } = $props();

	let error = $state('');

	const wsId = $derived(view.focusedWorkspaceId);
	const tabs = $derived(
		wsId ? view.tabs.filter((t) => t.workspaceId === wsId).sort((a, b) => a.number - b.number) : []
	);

	async function call(method: string, params: Record<string, unknown>) {
		error = '';
		try {
			await api.herdrCall(session, method, params);
		} catch (e) {
			error = api.errorText(e);
		}
	}
</script>

{#if wsId}
	<nav class="bar" aria-label="Tab space">
		<ul class="tabs">
			{#each tabs as t (t.id)}
				{@const marker = statusMarker(tabStatus(view.panes, t.id))}
				{@const isActive = t.id === view.focusedTabId}
				<li>
					<button
						class="tab"
						class:active={isActive}
						class:blocked={marker.kind === 'blocked'}
						aria-current={isActive ? 'true' : undefined}
						title={marker.text}
						onclick={() => call('tab.focus', { tab_id: t.id })}
					>
						<span class="marker {marker.kind}" aria-hidden="true"></span>
						<span class="label">{t.number}{t.label ? ` · ${t.label}` : ''}</span>
						<span class="panes">{t.paneCount} pane</span>
						<span class="sr-only">, {marker.text}</span>
					</button>
				</li>
			{/each}
		</ul>
		<button class="new" onclick={() => call('tab.create', { workspace_id: wsId, focus: true })}>
			<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
			Tab
		</button>
		{#if error}<span class="error" role="alert" title={error}>{error}</span>{/if}
	</nav>
{/if}

<style>
	.bar {
		display: flex;
		align-items: center;
		gap: 4px;
		min-height: 34px;
		padding: 0 8px;
		background: var(--chrome);
		border-bottom: 1px solid var(--line);
		overflow-x: auto;
		scrollbar-width: none;
		flex-shrink: 0;
	}
	.tabs {
		display: flex;
		gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.tab {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 26px;
		padding: 0 10px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.tab:hover {
		color: var(--text);
		background: var(--line);
	}
	.tab.active {
		background: var(--tab-active);
		color: var(--text);
	}
	.tab:focus-visible,
	.new:focus-visible {
		outline-offset: -2px;
	}
	.panes {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
	}
	.new {
		display: flex;
		align-items: center;
		gap: 4px;
		height: 26px;
		padding: 0 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.new:hover {
		color: var(--text);
		background: var(--line);
	}
	.tab.blocked .label {
		font-weight: 600;
	}
	.error {
		flex: 1;
		min-width: 120px;
		padding: 2px 0;
		color: var(--warn);
		font-size: 12px;
		line-height: 1.3;
		overflow-wrap: anywhere;
	}
</style>
