<script lang="ts">
	import { favoriteRows, type FavRow } from '../lib/favorites';
	import { focusSpace } from '../lib/navigate';
	import { statusMarker } from '../lib/sidebar';
	import { activate, active, openTab, openTabs, prefs, views } from '../lib/stores';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { CheckmarkCircle02Icon, SquareLock02Icon } from '@hugeicons/core-free-icons';

	const rows = $derived(favoriteRows($prefs.favoriteSpaces, $views, $openTabs));

	async function go(row: FavRow) {
		if (!row.open) openTab(row.session);
		else if ($active !== row.session) activate(row.session);
		await focusSpace(row.session, row.workspaceId);
	}
</script>

{#if rows.length > 0}
	<section class="favs" aria-labelledby="favs-title">
		<h2 id="favs-title" class="title">Favorit</h2>
		<ul>
			{#each rows as row (`${row.session}/${row.workspaceId}`)}
				{@const marker = statusMarker(row.status)}
				<li>
					<button class="row" class:dim={!row.open} onclick={() => go(row)}>
						<span class="marker {marker.kind}" aria-hidden="true"></span>
						<span class="text">
							{#if row.session === $active}
								{row.label}
							{:else}
								{row.session} › {row.label}
							{/if}
						</span>
						<span class="lock" class:done={row.done} aria-hidden="true" title={row.done ? 'Favorit selesai' : 'Favorit belum selesai'}>
							<HugeiconsIcon icon={row.done ? CheckmarkCircle02Icon : SquareLock02Icon} size={12} strokeWidth={1.8} />
						</span>
						<span class="sr-only">, favorit, {row.done ? 'selesai' : 'terkunci'}</span>
						{#if row.status}<span class="sr-only">, {marker.text}</span>{/if}
						{#if !row.open}<span class="sr-only">, session belum dibuka</span>{/if}
					</button>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.lock {
		display: inline-grid;
		place-items: center;
		flex-shrink: 0;
		margin-left: auto;
		color: var(--dim);
	}
	.lock.done {
		color: var(--ok);
	}
	.favs {
		margin-bottom: 8px;
	}
	.title {
		margin: 8px 0 4px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
	}
	ul {
		margin: 0;
		padding: 0;
	}
	li {
		list-style: none;
	}
	.row {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		width: 100%;
		padding: 4px 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover {
		background: var(--line);
	}
	.row.dim {
		opacity: 0.55;
	}
	.row:focus-visible {
		outline-offset: -2px;
	}
	.row .marker {
		margin-top: 5px;
	}
	.text {
		min-width: 0;
		overflow-wrap: anywhere;
	}
</style>
