<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import { memory } from '../lib/memory';
	import { chartGeometry, CHART_WINDOW_MS } from '../lib/queue';
	import type { Limits } from '../lib/limits';

	let { limits }: { limits: Pick<Limits, 'okMb' | 'tightMb' | 'lowMb'> } = $props();

	const W = 600;
	const H = 92;
	// Mounted only while the queue panel is open: history is fetched once, then each new
	// sample is appended.
	let history = $state<[number, number][]>([]);

	onMount(() => {
		api
			.memoryStatus()
			.then((st) => {
				const first = history[0]?.[0] ?? Infinity;
				history = [...st.history.filter(([t]) => t < first), ...history];
			})
			.catch(() => {});
		return memory.subscribe((s) => {
			if (!s || s.atMs <= 0 || history.at(-1)?.[0] === s.atMs) return;
			const from = s.atMs - CHART_WINDOW_MS;
			history = [...history.filter(([t]) => t >= from), [s.atMs, s.availMb]];
		});
	});

	const nowMs = $derived(history.at(-1)?.[0] ?? 0);
	const g = $derived(chartGeometry(history, nowMs, limits, W, H));
</script>

<figure class="chart">
	<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label="Grafik memori tersedia 10 menit terakhir">
		{#each g.lines as l, i (l.label)}
			<line x1="0" x2={W} y1={l.y} y2={l.y} class="limit l{i}" vector-effect="non-scaling-stroke" />
		{/each}
		{#if g.points}
			<polyline points={g.points} class="line" vector-effect="non-scaling-stroke" />
		{/if}
	</svg>
	<!-- Labels sit outside the stretched SVG so the text keeps its shape. -->
	{#each g.lines as l, i (l.label)}
		<span class="label l{i}" style:top="{(l.y / H) * 100}%">{l.label}</span>
	{/each}
	<figcaption class="axis"><span>10 menit lalu</span><span>sekarang</span></figcaption>
</figure>

<style>
	.chart {
		position: relative;
		margin: 0;
	}
	svg {
		display: block;
		width: 100%;
		height: 92px;
		border-bottom: 1px solid var(--line);
	}
	.line {
		fill: none;
		stroke: var(--ok);
		stroke-width: 2;
		stroke-linejoin: round;
	}
	.limit {
		stroke-width: 1;
		stroke-dasharray: 4 3;
		opacity: 0.7;
	}
	.limit.l0 {
		stroke: var(--warn);
	}
	.limit.l1 {
		stroke: var(--low);
	}
	.limit.l2 {
		stroke: var(--crit);
	}
	.label {
		position: absolute;
		right: 0;
		transform: translateY(-100%);
		font: 10px var(--mono);
		white-space: nowrap;
		pointer-events: none;
	}
	.label.l0 {
		color: var(--warn);
	}
	.label.l1 {
		color: var(--low);
	}
	.label.l2 {
		color: var(--crit);
	}
	.axis {
		display: flex;
		justify-content: space-between;
		margin-top: 4px;
		font: 10.5px var(--mono);
		color: var(--dim);
	}
</style>
