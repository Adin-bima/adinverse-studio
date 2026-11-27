<script lang="ts">
	import { formatSize } from '../lib/format';
	import { viewerZoom } from '../lib/zoom';

	let { dataUrl, name, mime, size }: { dataUrl: string; name: string; mime: string; size: number } = $props();
	let wish = $state(true);
	let dims = $state<[number, number] | null>(null);
	let failed = $state(false);
	// An svg without intrinsic size has nothing to show at 100%.
	const fit = $derived(wish || !dims || dims[0] === 0 || dims[1] === 0);
	const format = $derived(
		(mime.split('/')[1] ?? mime).split('+')[0].toUpperCase().replace('JPEG', 'JPG')
	);
	const info = $derived([format, dims && dims[0] > 0 && dims[1] > 0 ? `${dims[0]}×${dims[1]}` : '', formatSize(size)].filter(Boolean).join(' · '));

	$effect(() => {
		void dataUrl;
		failed = false;
		dims = null;
	});
</script>

<div class="image">
	<div class="bar" role="group" aria-label="Ukuran gambar">
		<button class:on={fit} aria-pressed={fit} onclick={() => (wish = true)}>Fit</button>
		<button class:on={!fit} aria-pressed={!fit} onclick={() => (wish = false)}>100%</button>
		<span class="info">{info}</span>
	</div>
	<div class="stage" class:fit class:zoomed={$viewerZoom !== 1} style:--z="var(--viewer-zoom, 1)">
		{#if failed}
			<p class="err" role="alert">Gambar tidak bisa ditampilkan</p>
		{:else}
			<!-- An <img> never runs svg scripts, which is why svg is not inlined. -->
			<img
				src={dataUrl}
				alt={name}
				decoding="async"
				onload={(e) => (dims = [e.currentTarget.naturalWidth, e.currentTarget.naturalHeight])}
				onerror={() => (failed = true)}
			/>
		{/if}
	</div>
</div>

<style>
	.image {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
	}
	.bar {
		display: flex;
		gap: 2px;
		padding: 4px 8px;
		border-bottom: 1px solid var(--line);
		flex-shrink: 0;
	}
	.bar button {
		padding: 2px 10px;
		border: 0;
		border-radius: 5px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.bar button.on {
		background: var(--tab-active);
		color: var(--text);
	}
	.info {
		margin-left: auto;
		align-self: center;
		color: var(--dim);
		font-size: 12px;
	}
	.err {
		color: var(--warn);
		font-size: 12px;
	}
	.stage {
		flex: 1;
		min-height: 0;
		overflow: auto;
		display: grid;
		place-items: center;
	}
	.stage.fit {
		overflow: hidden;
	}
	.stage.fit img {
		max-width: 100%;
		max-height: 100%;
		object-fit: contain;
	}
	.stage:not(.fit) img {
		max-width: none;
		margin: auto;
	}
	/* Viewer zoom scales on top of Fit / 100%; a zoomed fit view scrolls. */
	.stage img {
		zoom: var(--z);
	}
	.stage.fit.zoomed {
		overflow: auto;
	}
</style>
