<script lang="ts">
	import { openWithOtherApp } from '../lib/api';
	import { formatSize } from '../lib/format';

	let { root, rel, size, reason }: { root: string; rel: string; size: number; reason?: string } = $props();
</script>

<div class="binary">
	<p>{reason ? `${reason}, ${formatSize(size)}` : `File biner, ${formatSize(size)}`}</p>
	<button onclick={() => void openWithOtherApp(root, rel)}>Buka dengan aplikasi lain</button>
</div>

<style>
	.binary {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 10px;
		padding: 16px 12px;
		color: var(--dim);
		font-size: 13px;
	}
	p {
		margin: 0;
	}
	button {
		padding: 5px 12px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--chrome);
		color: var(--text);
		font: inherit;
		cursor: pointer;
	}
	button:hover {
		background: var(--tab-active);
	}
</style>
