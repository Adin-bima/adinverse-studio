<script lang="ts" module>
	// One automatic install per app run; later attempts come from the button.
	let autoInstallTried = false;
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { AlertCircleIcon, Download04Icon, RefreshIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';

	let { message, onRetry }: { message: string; onRetry: () => void } = $props();

	const notFound = $derived(message.startsWith('not found'));
	const windows = navigator.userAgent.includes('Windows');
	const manualCmd = windows
		? 'powershell -ExecutionPolicy Bypass -c "irm https://herdr.dev/install.ps1 | iex"'
		: 'curl -fsSL https://herdr.dev/install.sh | sh';

	let installing = $state(false);
	let installError = $state('');

	async function install() {
		installing = true;
		installError = '';
		try {
			await api.installHerdr();
			onRetry();
		} catch (e) {
			installError = api.errorText(e);
		} finally {
			installing = false;
		}
	}

	onMount(() => {
		if (notFound && !autoInstallTried) {
			autoInstallTried = true;
			void install();
		}
	});
</script>

<div class="screen">
	<div class="card">
		{#if notFound && installing}
			<span class="icon spin"><HugeiconsIcon icon={RefreshIcon} size={18} strokeWidth={1.8} /></span>
			<h1>Memasang herdr…</h1>
			<p>herdr belum ada di komputer ini, jadi dipasang otomatis dari herdr.dev. Biasanya kurang dari satu menit.</p>
		{:else}
			<span class="icon"><HugeiconsIcon icon={AlertCircleIcon} size={18} strokeWidth={1.8} /></span>
			<h1>{notFound ? 'herdr belum terpasang' : 'Daftar session gagal dimuat'}</h1>
			<pre class="message">{installError || message}</pre>
			{#if notFound}
				<p>Pastikan ada koneksi internet, lalu pasang lagi. Atau pasang manual di terminal:</p>
				<pre class="cmd">{manualCmd}</pre>
			{/if}
			<div class="actions">
				{#if notFound}
					<button class="primary" onclick={install}>
						<HugeiconsIcon icon={Download04Icon} size={16} strokeWidth={1.8} />
						Pasang herdr
					</button>
				{/if}
				<button class={notFound ? '' : 'primary'} onclick={onRetry}>
					<HugeiconsIcon icon={RefreshIcon} size={16} strokeWidth={1.8} />
					Coba lagi
				</button>
			</div>
		{/if}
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
	.spin {
		display: inline-flex;
		color: var(--dim);
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.spin {
			animation: none;
		}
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
	.actions {
		display: flex;
		gap: 8px;
	}
</style>
