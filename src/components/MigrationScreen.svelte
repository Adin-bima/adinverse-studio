<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { AlertCircleIcon, RefreshIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { retryMigration } from '../lib/migration';

	let { onRetry }: { onRetry: () => void } = $props();

	let busy = $state(false);
	let error = $state('');

	async function retry() {
		busy = true;
		error = '';
		try {
			await retryMigration();
			onRetry();
		} catch (e) {
			error = api.errorText(e);
		} finally {
			busy = false;
		}
	}
</script>

<div class="screen">
	<div class="card">
		<span class="icon"><HugeiconsIcon icon={AlertCircleIcon} size={18} strokeWidth={1.8} /></span>
		<h1>Data lama belum dipindahkan</h1>
		<p>Herdr Shell lama masih berjalan. Tutup dulu, lalu klik Coba lagi.</p>
		{#if error}<pre class="message">{error}</pre>{/if}
		<div class="actions">
			<button class="primary" onclick={retry} disabled={busy}>
				<HugeiconsIcon icon={RefreshIcon} size={16} strokeWidth={1.8} />
				Coba lagi
			</button>
		</div>
	</div>
</div>

<style>
	.screen {
		display: grid;
		place-items: center;
		height: 100%;
		padding: 24px;
		background: var(--bg);
	}
	.card {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		max-width: 560px;
	}
	.icon {
		color: var(--warn);
	}
	h1 {
		margin: 0;
		font-size: 18px;
		font-weight: 600;
	}
	p {
		margin: 0;
		color: var(--dim);
	}
	pre {
		margin: 0;
		padding: 10px 12px;
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--chrome);
		font-family: var(--mono);
		font-size: 12px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		color: var(--warn);
	}
	.actions {
		display: flex;
		gap: 8px;
	}
</style>
