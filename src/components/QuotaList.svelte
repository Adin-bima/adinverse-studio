<script lang="ts">
	import type { QuotaRow } from '../lib/quota';

	let { rows }: { rows: QuotaRow[] } = $props();
</script>

{#if rows.length}
	<h2 class="title">Kuota</h2>
	<ul class="quota">
		{#each rows as r (r.key)}
			<li class="cell" class:full={r.full}>
				<span class="key">{r.key}</span>
				<span class="value">{r.value}{#if r.full}<span class="sr-only">, penuh</span>{/if}</span>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.title {
		margin: 12px 0 6px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.quota {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 2px 12px;
		margin: 0;
		padding: 0 6px;
		list-style: none;
		font-family: var(--mono);
		font-size: 11px;
		color: var(--dim);
	}
	.cell {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		min-width: 0;
	}
	.key {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cell.full {
		color: var(--warn);
	}
</style>
