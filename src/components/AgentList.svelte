<script lang="ts">
	import OtherSessions from './OtherSessions.svelte';
	import type { SessionCount } from '../lib/other-sessions';
	import type { AgentRow } from '../lib/agents';
	import { isUnseen, unseenText } from '../lib/seen';
	import { statusMarker } from '../lib/sidebar';
	import { seenMap, views } from '../lib/stores';
	import type { AgentStatus } from '../lib/types';

	let {
		title,
		rows,
		status,
		onPick,
		showSession = true,
		others = [],
		othersLabel = ''
	}: {
		title: string;
		rows: AgentRow[];
		status: AgentStatus;
		onPick: (r: AgentRow) => void;
		/** Prefix rows with their session; off when the list is already one session. */
		showSession?: boolean;
		/** Other sessions with agents of this status, and the line's wording (`N … di sesi lain`). */
		others?: SessionCount[];
		othersLabel?: string;
	} = $props();

	const marker = $derived(statusMarker(status));
	function unseenRow(r: AgentRow): boolean {
		const pane = $views[r.session]?.panes.find((p) => p.id === r.paneId);
		return !!pane && isUnseen(pane, $seenMap[r.session]?.[r.paneId]);
	}
	const headingId = $derived(`agents-${status}`);
</script>

<section class="agents" aria-labelledby={headingId}>
	<h2 id={headingId}>{title} <span class="count">{rows.length}</span></h2>
	{#if rows.length === 0}
		<p class="empty">Tidak ada</p>
	{:else}
		<ul>
			{#each rows as r (`${r.session}/${r.paneId}`)}
				{@const unseen = unseenRow(r)}
				<li>
					<button class="agent" title={unseenText(marker.text, unseen)} onclick={() => onPick(r)}>
						<span class="marker {marker.kind}" class:unseen aria-hidden="true"></span>
						<span class="text">
							<span class="desc" class:strong={status === 'blocked'}>{r.description}</span>
							<span class="where">{showSession ? `${r.session} › ` : ''}{r.spaceName}</span>
						</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
	{#if others.length > 0}
		<p class="others"><OtherSessions text={othersLabel} sessions={others} /></p>
	{/if}
</section>

<style>
	.agents {
		margin-top: 12px;
	}
	h2 {
		margin: 0 0 4px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
	}
	.count {
		font-family: var(--mono);
		font-weight: 400;
	}
	.empty {
		margin: 0;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
	}
	.others {
		margin: 4px 0 0;
		padding: 0 6px;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.agent {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		width: 100%;
		padding: 5px 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.agent:hover {
		background: var(--line);
	}
	.agent:focus-visible {
		outline-offset: -2px;
	}
	.agent .marker {
		margin-top: 6px;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.desc,
	.where {
		overflow-wrap: anywhere;
	}
	.desc.strong {
		font-weight: 600;
	}
	.where {
		color: var(--dim);
		font-size: 12px;
	}
</style>
