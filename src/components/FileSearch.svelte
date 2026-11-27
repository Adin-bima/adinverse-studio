<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Search01Icon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { charWidth, filesOf } from '../lib/explorer';
	import { middleEllipsis, rankFiles } from '../lib/paths';

	let {
		root,
		title,
		onPick,
		onClose
	}: {
		root: string;
		title: string;
		onPick: (rel: string) => void;
		onClose: () => void;
	} = $props();

	const LIMIT = 50;
	let query = $state('');
	let files = $state.raw<string[] | null>(null);
	let truncated = $state(false);
	let error = $state('');
	let idx = $state(0);
	let input: HTMLInputElement | undefined = $state();
	let listEl: HTMLUListElement | undefined = $state();
	let maxChars = $state(80);
	let returnFocus: HTMLElement | null = null;

	const results = $derived(files ? rankFiles(files, query, LIMIT) : []);

	$effect(() => {
		void query;
		idx = 0;
	});

	onMount(() => {
		returnFocus = document.activeElement as HTMLElement | null;
		input?.focus();
		filesOf(root)
			.then((l) => {
				files = l.files;
				truncated = l.truncated;
			})
			.catch((e) => (error = api.errorText(e)));
	});

	onDestroy(() => returnFocus?.focus?.());

	$effect(() => {
		const el = listEl;
		if (!el) return;
		const ro = new ResizeObserver(() => {
			// Row padding is 24 px; the rest holds the path.
			maxChars = Math.max(10, Math.floor((el.clientWidth - 24) / charWidth(el)));
		});
		ro.observe(el);
		return () => ro.disconnect();
	});

	async function move(i: number) {
		if (results.length === 0) return;
		idx = (i + results.length) % results.length;
		await tick();
		document.getElementById(`file-search-${idx}`)?.scrollIntoView({ block: 'nearest' });
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') move(idx + 1);
		else if (e.key === 'ArrowUp') move(idx - 1);
		else if (e.key === 'Enter') {
			const rel = results[idx];
			if (rel) onPick(rel);
		} else if (e.key === 'Escape') onClose();
		else return;
		e.preventDefault();
	}
</script>

<!-- Clicking the backdrop closes; the dialog itself stops the click. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
	<div
		class="dialog ui-zoom"
		role="dialog"
		aria-modal="true"
		tabindex="-1"
		aria-label="Cari file di {title}"
		onclick={(e) => e.stopPropagation()}
		onkeydown={(e) => {
			// The input is the only focus stop: keep Tab inside the dialog.
			if (e.key === 'Tab') {
				e.preventDefault();
				input?.focus();
			}
		}}
	>
		<label class="field">
			<HugeiconsIcon icon={Search01Icon} size={16} strokeWidth={1.8} />
			<input
				bind:this={input}
				bind:value={query}
				role="combobox"
				aria-expanded={results.length > 0}
				aria-controls="file-search-list"
				aria-autocomplete="list"
				aria-activedescendant={results[idx] ? `file-search-${idx}` : undefined}
				aria-label="Nama file"
				placeholder="Cari file di {title}"
				spellcheck="false"
				autocomplete="off"
				onkeydown={onKeydown}
			/>
		</label>
		<ul id="file-search-list" class="list" role="listbox" aria-label="Hasil" bind:this={listEl}>
			{#each results as rel, i (rel)}
				<li
					id="file-search-{i}"
					class="item"
					class:sel={i === idx}
					role="option"
					aria-selected={i === idx}
					title={rel}
					onclick={() => onPick(rel)}
					onmousemove={() => (idx = i)}
				>
					{middleEllipsis(rel, maxChars)}
				</li>
			{/each}
		</ul>
		{#if error}
			<p class="note">Daftar file tidak bisa dimuat: {error}</p>
		{:else if !files}
			<p class="note">Memuat daftar file…</p>
		{:else if !query.trim()}
			<p class="note">Ketik sebagian nama file.</p>
		{:else if results.length === 0}
			<p class="note">Tidak ada yang cocok.</p>
		{/if}
		{#if truncated}
			<p class="note">Hanya 50.000 file pertama yang dicari.</p>
		{/if}
	</div>
</div>

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		z-index: 50;
		display: flex;
		justify-content: center;
		align-items: flex-start;
		padding: 64px 16px 16px;
		background: rgb(0 0 0 / 0.35);
	}
	.dialog {
		display: flex;
		flex-direction: column;
		width: min(640px, 100%);
		max-height: min(560px, 100%);
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		box-shadow: 0 12px 32px rgb(0 0 0 / 0.5);
		overflow: hidden;
	}
	.field {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 0 12px;
		border-bottom: 1px solid var(--line);
		color: var(--dim);
	}
	input {
		flex: 1;
		min-width: 0;
		height: 40px;
		border: 0;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 14px;
		outline: 0;
	}
	.list {
		margin: 0;
		padding: 4px 0;
		list-style: none;
		overflow-y: auto;
	}
	.list:empty {
		display: none;
	}
	.item {
		padding: 4px 12px;
		font-family: var(--mono);
		font-size: 12px;
		white-space: nowrap;
		overflow: hidden;
		cursor: pointer;
	}
	.item.sel {
		background: var(--tab-active);
	}
	.note {
		margin: 0;
		padding: 8px 12px;
		color: var(--dim);
	}
</style>
