<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { errorText } from '../lib/api';
	import { renameKey } from '../lib/rename';
	import { toast } from '../lib/toast';

	let {
		value,
		sub,
		label = 'Nama baru',
		placeholder,
		onCommit,
		onCancel
	}: {
		value: string;
		/** Small line under the field that stays visible while editing. */
		sub?: string;
		/** Accessible name of the field. */
		label?: string;
		/** Shown while the field is empty (e.g. the automatic name). */
		placeholder?: string;
		/** Saves; the caller ends editing. A rejection restores the old name with a toast. */
		onCommit: (v: string) => Promise<void>;
		onCancel: () => void;
	} = $props();

	let text = $state('');
	let busy = $state(false);
	let done = false;
	let input: HTMLInputElement;

	onMount(() => {
		text = value;
		input.focus();
		input.select();
	});

	// Removed mid-edit (the item went away): end editing without saving.
	onDestroy(() => {
		if (done) return;
		done = true;
		onCancel();
	});

	async function commit() {
		if (done) return;
		done = true;
		busy = true;
		try {
			await onCommit(text);
		} catch (e) {
			toast(errorText(e));
			onCancel();
		} finally {
			busy = false;
		}
	}

	function cancel() {
		if (done) return;
		done = true;
		onCancel();
	}

	function onKeydown(e: KeyboardEvent) {
		// Keys typed here never reach the item, the sidebar or app shortcuts.
		e.stopPropagation();
		const k = renameKey(e);
		if (!k) return;
		e.preventDefault();
		if (k === 'commit') commit();
		else cancel();
	}
</script>

<span class="rename">
	<input
		bind:this={input}
		bind:value={text}
		class="field"
		aria-label={label}
		{placeholder}
		autocomplete="off"
		spellcheck="false"
		readonly={busy}
		onkeydown={onKeydown}
		onblur={commit}
	/>
	{#if sub}<span class="sub">{sub}</span>{/if}
</span>

<style>
	.rename {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		gap: 2px;
	}
	.field {
		width: 100%;
		min-width: 60px;
		padding: 1px 4px;
		border: 1px solid var(--working);
		border-radius: 4px;
		outline: 0;
		background: var(--bg);
		color: var(--text);
		font: inherit;
	}
	.sub {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		overflow-wrap: anywhere;
	}
</style>
