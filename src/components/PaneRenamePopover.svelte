<script lang="ts">
	import InlineRename from './InlineRename.svelte';

	type Box = { left: number; top: number; width: number; height: number };

	let {
		value,
		placeholder,
		at,
		bounds,
		onCommit,
		onCancel
	}: {
		value: string;
		/** herdr's automatic name, shown while the field is empty. */
		placeholder?: string;
		/** The pane's rect in px relative to the terminal host. */
		at: Box;
		/** Size of the terminal host; the popover stays inside it. */
		bounds: { w: number; h: number };
		onCommit: (v: string) => Promise<void>;
		onCancel: () => void;
	} = $props();

	const MARGIN = 8;
	const WIDTH = 280;

	// Top-left of the pane, clamped to the visible part of the host.
	const width = $derived(Math.max(160, Math.min(WIDTH, at.width - 2 * MARGIN, bounds.w - 2 * MARGIN)));
	const left = $derived(
		Math.max(MARGIN, Math.min(at.left + MARGIN, bounds.w - width - MARGIN))
	);
	const top = $derived(Math.max(MARGIN, Math.min(at.top + MARGIN, bounds.h - 64)));
</script>

<div class="popover" role="dialog" aria-label="Rename pane" style:left="{left}px" style:top="{top}px" style:width="{width}px">
	<span class="title">Nama pane</span>
	<InlineRename {value} {placeholder} label="Nama pane" {onCommit} {onCancel} />
	<span class="hint">Kosongkan untuk nama otomatis</span>
</div>

<style>
	.popover {
		position: absolute;
		z-index: 5;
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 8px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--chrome);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
		font-size: 12px;
	}
	.title {
		color: var(--text);
		font-weight: 600;
	}
	.hint {
		color: var(--dim);
		font-size: 11px;
	}
</style>
