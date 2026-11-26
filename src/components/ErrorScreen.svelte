<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { AlertCircleIcon, RefreshIcon } from '@hugeicons/core-free-icons';

	let { message, onRetry }: { message: string; onRetry: () => void } = $props();

	const notFound = $derived(message.startsWith('not found'));
</script>

<div class="screen">
	<div class="card">
		<span class="icon"><HugeiconsIcon icon={AlertCircleIcon} size={18} strokeWidth={1.8} /></span>
		<h1>{notFound ? 'herdr tidak ditemukan' : 'Daftar session gagal dimuat'}</h1>
		<pre class="message">{message}</pre>
		{#if notFound}
			<p>Pastikan herdr terpasang dan ada di PATH login shell. Cek di terminal:</p>
			<pre class="cmd">herdr --version</pre>
		{/if}
		<button class="primary" onclick={onRetry}>
			<HugeiconsIcon icon={RefreshIcon} size={16} strokeWidth={1.8} />
			Coba lagi
		</button>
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
	}
	.message {
		color: var(--warn);
	}
</style>
