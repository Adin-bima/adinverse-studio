<script lang="ts">
	import { tick } from 'svelte';
	import { middleEllipsis } from '../lib/paths';
	import { charWidth, copyPath } from '../lib/explorer';

	let { title, path }: { title: string; path: string } = $props();

	let pathEl: HTMLSpanElement | undefined = $state();
	let maxChars = $state(400);
	const shown = $derived(middleEllipsis(path, maxChars));

	/** Width estimate from the average glyph, then one correction if it still overflows. */
	async function fit() {
		const el = pathEl;
		if (!el || el.clientWidth === 0) return;
		const cw = charWidth(el);
		maxChars = Math.max(4, Math.floor(el.clientWidth / cw));
		await tick();
		const over = el.scrollWidth - el.clientWidth;
		if (over > 0) maxChars = Math.max(4, maxChars - Math.ceil(over / cw) - 1);
	}

	$effect(() => {
		const el = pathEl;
		if (!el) return;
		const ro = new ResizeObserver(() => fit());
		ro.observe(el);
		return () => ro.disconnect();
	});

	$effect(() => {
		void path;
		fit();
	});
</script>

<button class="header" title={path} aria-label="Salin path {path}" onclick={() => copyPath(path)}>
	{#if title}
		<span class="title">{title}</span>
		<span class="sep" aria-hidden="true">·</span>
	{/if}
	<span class="path" bind:this={pathEl}>{shown}</span>
</button>

<style>
	.header {
		display: flex;
		align-items: center;
		gap: 6px;
		width: 100%;
		min-width: 0;
		height: 30px;
		padding: 0 10px;
		border: 0;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		text-align: left;
		white-space: nowrap;
		cursor: pointer;
	}
	.header:hover {
		background: var(--line);
		color: var(--text);
	}
	.header:focus-visible {
		outline-offset: -2px;
	}
	.title {
		flex-shrink: 0;
		max-width: 45%;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text);
		font-weight: 600;
	}
	.path {
		flex: 1 1 0;
		min-width: 0;
		overflow: hidden;
		font-family: var(--mono);
		font-size: 11px;
	}
</style>
