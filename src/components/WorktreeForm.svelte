<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';

	let {
		session,
		workspaceId,
		onDone
	}: { session: string; workspaceId: string; onDone: () => void } = $props();

	let branch = $state('');
	let base = $state('');
	let error = $state('');
	let busy = $state(false);
	let branchEl: HTMLInputElement;

	onMount(() => branchEl.focus());

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		const b = branch.trim();
		if (!b) {
			error = 'Nama branch wajib diisi';
			return;
		}
		busy = true;
		error = '';
		const params: Record<string, unknown> = { branch: b, workspace_id: workspaceId, focus: true };
		if (base.trim()) params.base = base.trim();
		try {
			await api.herdrCall(session, 'worktree.create', params);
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
	<label>
		<span>Branch</span>
		<input bind:this={branchEl} bind:value={branch} autocomplete="off" spellcheck="false" />
	</label>
	<label>
		<span>Base (opsional)</span>
		<input bind:value={base} autocomplete="off" spellcheck="false" placeholder="branch saat ini" />
	</label>
	{#if error}<p class="error" role="alert">{error}</p>{/if}
	<div class="actions">
		<button type="button" class="ghost" onclick={onDone}>Batal</button>
		<button type="submit" class="primary" disabled={busy}>Buat worktree</button>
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
