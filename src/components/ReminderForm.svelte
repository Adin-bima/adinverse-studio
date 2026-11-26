<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';

	/** `create` asks for a message too; `edit` only changes the time. */
	let {
		id = null,
		onDone
	}: { id?: string | null; onDone: () => void } = $props();

	let at = $state('');
	let message = $state('');
	let error = $state('');
	let busy = $state(false);
	let firstEl = $state<HTMLInputElement | null>(null);

	onMount(() => firstEl?.focus());

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!at.trim()) {
			error = 'Waktu wajib diisi';
			return;
		}
		if (!id && !message.trim()) {
			error = 'Pesan wajib diisi';
			return;
		}
		busy = true;
		error = '';
		try {
			if (id) await api.reminderReschedule(id, at.trim());
			else await api.reminderAdd(at.trim(), message.trim());
			onDone();
		} catch (err) {
			error = api.errorText(err);
		} finally {
			busy = false;
		}
	}
</script>

<!-- Esc anywhere in the form cancels it. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form class="form" onsubmit={submit} onkeydown={(e) => e.key === 'Escape' && onDone()}>
	{#if !id}
		<label>
			<span>Pesan</span>
			<input bind:this={firstEl} bind:value={message} autocomplete="off" />
		</label>
		<label>
			<span>Waktu</span>
			<input bind:value={at} autocomplete="off" spellcheck="false" placeholder="+30m, 09:00, 2026-11-27T09:00" />
		</label>
	{:else}
		<label>
			<span>Waktu baru</span>
			<input bind:this={firstEl} bind:value={at} autocomplete="off" spellcheck="false" placeholder="+30m, 09:00, 2026-11-27T09:00" />
		</label>
	{/if}
	{#if error}<p class="error" role="alert">{error}</p>{/if}
	<div class="actions">
		<button type="button" class="ghost" onclick={onDone}>Batal</button>
		<button type="submit" class="primary" disabled={busy}>{id ? 'Ubah waktu' : 'Buat pengingat'}</button>
	</div>
</form>

<style>
	.form {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin: 6px 0;
		padding: 10px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--bg);
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 3px;
		font-size: 12px;
		color: var(--dim);
	}
	input {
		padding: 5px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--chrome);
		color: var(--text);
		font: inherit;
		font-size: 13px;
	}
	input:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.error {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: 6px;
	}
	.ghost {
		padding: 7px 12px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		cursor: pointer;
	}
	.ghost:hover {
		color: var(--text);
		background: var(--line);
	}
</style>
