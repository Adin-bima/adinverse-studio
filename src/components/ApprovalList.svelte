<script lang="ts">
	import * as api from '../lib/api';
	import { approvalLine, bulkApprovable, groupApprovals } from '../lib/team-auto';
	import { teams } from '../lib/studio-store';

	let {
		entries,
		compact = false,
		onFocusPane
	}: { entries: api.ApprovalEntry[]; compact?: boolean; onFocusPane: (session: string, pane: string) => void } = $props();

	let error = $state('');
	const groups = $derived(groupApprovals(entries));
	const paused = (session: string, team: string) => $teams.some((t) => t.session === session && t.name === team && t.paused === true);

	async function decide(id: string, approve: boolean) {
		error = '';
		try {
			await api.approvalDecide(id, approve);
		} catch (e) {
			error = api.errorText(e);
		}
	}
	async function decideAll(session: string, team: string) {
		error = '';
		try {
			await api.approvalDecideTeam(session, team, true);
		} catch (e) {
			error = api.errorText(e);
		}
	}
</script>

<section class="approvals" class:compact aria-label="Approval">
	{#each groups as g (`${g.session}/${g.team}`)}
		{@const hold = paused(g.session, g.team)}
		<div class="group">
			<div class="head">
				<h3>{g.team}</h3>
				{#if bulkApprovable(g.entries).length > 0}
					<button class="btn" disabled={hold} onclick={() => decideAll(g.session, g.team)}>Setujui semua</button>
				{/if}
				{#if hold}<span class="hold">Tim dijeda</span>{/if}
			</div>
			<ul>
				{#each g.entries as e (e.id)}
					<li>
						<span class="line">{approvalLine(e)}</span>
						{#if e.kind === 'makefileChanged'}
							<pre class="diff" aria-label="Perubahan Makefile tim">{e.summary}</pre>
						{/if}
						<span class="btns">
							{#if e.kind === 'decision'}
								<button class="btn" onclick={() => onFocusPane(e.session, e.pane)}>Buka pane</button>
							{:else}
								<button class="btn" disabled={hold} onclick={() => decide(e.id, true)}>Setujui</button>
								<button class="btn" disabled={hold} onclick={() => decide(e.id, false)}>Tolak</button>
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/each}
	{#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
	.approvals {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin: 4px 0;
	}
	h3 {
		margin: 0;
		font-size: 12px;
		font-weight: 600;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.hold {
		color: var(--warn);
		font-size: 12px;
	}
	ul {
		margin: 4px 0 0;
		padding: 0;
		list-style: none;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	li {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.line {
		overflow-wrap: anywhere;
	}
	.diff {
		margin: 2px 0;
		padding: 4px 6px;
		max-height: 200px;
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: 6px;
		font-size: 11px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.compact .line {
		font-size: 12px;
	}
	.btns {
		display: flex;
		gap: 6px;
	}
	.btn {
		padding: 2px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.btn:hover:not(:disabled) {
		background: var(--line);
	}
	.btn:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}
	.error {
		margin: 0;
		color: var(--danger);
	}
</style>
