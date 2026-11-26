<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlayIcon } from '@hugeicons/core-free-icons';

	let {
		name,
		message,
		error = false,
		onStart
	}: { name: string; message?: string; error?: boolean; onStart: () => void } = $props();
</script>

<div class="stopped">
	<div class="card">
		<h2>{error ? `${name} gagal dibuka` : `${name} sedang berhenti`}</h2>
		{#if error && message}
			<p class="message">{message}</p>
		{/if}
		<button class="primary" onclick={onStart}>
			<HugeiconsIcon icon={PlayIcon} size={16} strokeWidth={1.8} />
			Start dan attach
		</button>
	</div>
</div>

<style>
	.stopped {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		background: var(--bg);
	}
	.card {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		max-width: 460px;
		padding: 24px;
	}
	h2 {
		margin: 0;
		font-size: 16px;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.message {
		margin: 0;
		color: var(--warn);
		font-family: var(--mono);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
</style>
