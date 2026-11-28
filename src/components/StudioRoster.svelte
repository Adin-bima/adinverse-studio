<script lang="ts">
	import { onMount } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { gateUsage } from '../lib/gates';
	import { teamMenu } from '../lib/menus';
	import { askConfirm, openMenu } from '../lib/menu-store';
	import { jumpToAgent } from '../lib/navigate';
	import { filterStudio, studioGroups, type StudioFilter, type StudioGroup, type StudioRow } from '../lib/studio-sidebar';
	import { personaLabels, teams } from '../lib/studio-store';
	import { collapsed, toggleCollapsed } from '../lib/stores';
	import { toast } from '../lib/toast';
	import type { SessionView } from '../lib/types';
	import TeamGroup from './TeamGroup.svelte';

	let {
		session,
		view,
		query,
		filter,
		ignoreCollapse,
		onNewTeam,
		canNewTeam
	}: {
		session: string;
		view: SessionView | null;
		query: string;
		filter: StudioFilter;
		ignoreCollapse: boolean;
		onNewTeam: () => void;
		canNewTeam: boolean;
	} = $props();

	let now = $state(Date.now());
	onMount(() => {
		const t = setInterval(() => (now = Date.now()), 60_000);
		return () => clearInterval(t);
	});

	const all = $derived(studioGroups($teams, session, view, $gateUsage, $personaLabels, now));
	const shown = $derived(filterStudio(all, query, filter));
	const collapsedKeys = $derived(new Set($collapsed[session] ?? []));
	const activePane = $derived(view?.focusedPaneId ?? null);
	const searching = $derived(query.trim() !== '' || filter !== 'all');

	function pick(row: StudioRow) {
		jumpToAgent({ session, workspaceId: row.workspaceId, paneId: row.pane });
	}

	function menuAt(g: StudioGroup, at: { x: number; y: number }) {
		const model = teamMenu({ collapsed: collapsedKeys.has(g.key), name: g.name });
		openMenu(model, at, async (id) => {
			if (id === 'toggle') toggleCollapsed(session, g.key);
			else if (id === 'closeTeam') {
				const ok = await askConfirm({
					title: `Tutup tim ${g.name}?`,
					body: `Tutup tim ${g.name}? Semua pane tim ditutup, folder hasil tetap.`,
					confirmLabel: 'Tutup tim',
					danger: true
				});
				if (!ok) return;
				try {
					await api.teamClose(session, g.name);
				} catch (e) {
					toast(api.errorText(e));
				}
			}
		});
	}
</script>

{#if shown.length === 0}
	<p class="empty">{searching ? 'Tidak ada tim yang cocok' : 'Belum ada tim. Buat dengan + Tim.'}</p>
{:else}
	<ul class="groups" aria-label="Tim">
		{#each shown as group (group.key)}
			<TeamGroup
				{group}
				collapsed={!ignoreCollapse && collapsedKeys.has(group.key)}
				{activePane}
				onToggle={(key) => toggleCollapsed(session, key)}
				onMenu={menuAt}
				onPick={pick}
			/>
		{/each}
	</ul>
{/if}

<div class="create">
	<button
		class="add"
		onclick={onNewTeam}
		disabled={!canNewTeam}
		title={canNewTeam ? undefined : 'Fokuskan space dulu untuk memilih folder tim'}
	>
		<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
		Tim
	</button>
</div>

<style>
	.groups {
		margin: 0;
		padding: 0;
	}
	.empty {
		margin: 4px 6px;
		color: var(--dim);
		font-size: 12px;
	}
	.create {
		display: flex;
		gap: 4px;
		flex-wrap: wrap;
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
</style>
