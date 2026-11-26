<script lang="ts">
	import { onDestroy } from 'svelte';
	import { setViewerLayout, viewer } from '../lib/stores';
	import { inEdgeZone, openOtherSide, ratioAt, setRatio } from '../lib/viewer-state';
	import ViewerPane from './ViewerPane.svelte';

	let box: HTMLDivElement | undefined = $state();
	let zone = $state(false);
	let stopDrag: (() => void) | null = null;

	const row = $derived($viewer.split === 'row');
	const two = $derived($viewer.groups.length > 1);

	function startResize(e: PointerEvent) {
		if (!box) return;
		e.preventDefault();
		const el = e.currentTarget as HTMLElement;
		el.setPointerCapture(e.pointerId);
		const move = (m: PointerEvent) => {
			if (!box) return;
			const r = box.getBoundingClientRect();
			const next = row ? ratioAt(m.clientX - r.left, r.width) : ratioAt(m.clientY - r.top, r.height);
			setViewerLayout((s) => setRatio(s, next));
		};
		const up = () => {
			el.removeEventListener('pointermove', move);
			el.removeEventListener('pointerup', up);
			el.removeEventListener('pointercancel', up);
		};
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
		el.addEventListener('pointercancel', up);
	}

	function resizeKey(e: KeyboardEvent) {
		const dir = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : 0;
		if (!dir) return;
		e.preventDefault();
		setViewerLayout((s) => setRatio(s, s.ratio + dir * 0.05));
	}

	/** Tab drag by pointer: dropping in the far-edge strip opens the file on the other side. */
	function startTabDrag(gi: number, ti: number, e: PointerEvent) {
		// Only the first group drags toward the far edge; from the second the other side is the near one.
		if (e.button !== 0 || !box || gi !== 0) return;
		stopDrag?.();
		const sx = e.clientX;
		const sy = e.clientY;
		let active = false;
		let prevSelect = '';
		const inZone = (m: PointerEvent) => {
			if (!box) return false;
			const r = box.getBoundingClientRect();
			return inEdgeZone(m.clientX - r.left, m.clientY - r.top, r.width, r.height, $viewer.split);
		};
		const move = (m: PointerEvent) => {
			if (!active && Math.hypot(m.clientX - sx, m.clientY - sy) < 6) return;
			if (!active) {
				active = true;
				prevSelect = document.body.style.userSelect;
				document.body.style.userSelect = 'none';
			}
			m.preventDefault();
			zone = inZone(m);
		};
		const end = () => {
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', up);
			window.removeEventListener('pointercancel', end);
			window.removeEventListener('keydown', key, true);
			if (active) document.body.style.userSelect = prevSelect;
			zone = false;
			stopDrag = null;
		};
		const up = (m: PointerEvent) => {
			const drop = active && inZone(m);
			end();
			if (drop) setViewerLayout((s) => openOtherSide(s, gi as 0 | 1, ti));
		};
		const key = (k: KeyboardEvent) => {
			if (k.key !== 'Escape') return;
			k.stopPropagation();
			end();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', up);
		window.addEventListener('pointercancel', end);
		window.addEventListener('keydown', key, true);
		stopDrag = end;
	}

	onDestroy(() => stopDrag?.());
</script>

<div class="groups" class:row class:column={!row} bind:this={box}>
	{#each $viewer.groups as g, gi (gi)}
		{#if gi === 1}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
			<div
				class="sep"
				role="separator"
				aria-orientation={row ? 'vertical' : 'horizontal'}
				aria-label="Pembagi penampil"
				aria-valuemin={20}
				aria-valuemax={80}
				aria-valuenow={Math.round($viewer.ratio * 100)}
				tabindex="0"
				onpointerdown={startResize}
				onkeydown={resizeKey}
			></div>
		{/if}
		<div class="group" style:flex={two ? (gi === 0 ? $viewer.ratio : 1 - $viewer.ratio) : 1}>
			<ViewerPane {gi} group={g} focused={gi === $viewer.lastGroup} onTabDrag={(ti, e) => startTabDrag(gi, ti, e)} />
		</div>
	{/each}
	{#if zone}
		<div class="drop" class:row class:column={!row} aria-hidden="true"></div>
	{/if}
</div>

<style>
	.groups {
		position: relative;
		display: flex;
		flex: 1;
		min-width: 0;
		min-height: 0;
	}
	.groups.column {
		flex-direction: column;
	}
	.group {
		display: flex;
		min-width: 0;
		min-height: 0;
	}
	.sep {
		flex-shrink: 0;
		background: var(--line);
	}
	.row .sep {
		width: 5px;
		cursor: col-resize;
	}
	.column .sep {
		height: 5px;
		cursor: row-resize;
	}
	.sep:hover,
	.sep:focus-visible {
		background: var(--working);
	}
	.drop {
		position: absolute;
		background: color-mix(in srgb, var(--working) 22%, transparent);
		pointer-events: none;
	}
	.drop.row {
		top: 0;
		bottom: 0;
		right: 0;
		width: 48px;
		border-left: 3px solid var(--working);
	}
	.drop.column {
		left: 0;
		right: 0;
		bottom: 0;
		height: 48px;
		border-top: 3px solid var(--working);
	}
</style>
