<script lang="ts">
	import { onMount } from 'svelte';

	let {
		existing,
		onSave,
		onCancel
	}: {
		/** Names already saved; a match asks before replacing. */
		existing: string[];
		onSave: (name: string) => void;
		onCancel: () => void;
	} = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let input: HTMLInputElement;
	let text = $state('');
	let replacing = $state(false);
	let answered = false;

	const name = $derived(text.trim());

	function finish(ok: boolean) {
		if (answered) return;
		answered = true;
		if (ok) onSave(name);
		else onCancel();
	}

	function submit(e: Event) {
		e.preventDefault();
		if (!name) return;
		if (!replacing && existing.includes(name)) {
			replacing = true;
			return;
		}
		finish(true);
	}

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		input.focus();
		return () => {
			if (before?.isConnected) before.focus();
		};
	});
</script>

<dialog
	bind:this={dialog}
	class="dialog ui-zoom"
	aria-labelledby="{uid}-title"
	oncancel={(e) => {
		e.preventDefault();
		finish(false);
	}}
	onclose={() => finish(false)}
>
	<form onsubmit={submit}>
		<h2 id="{uid}-title" class="title">Simpan layout ini</h2>
		<label class="field">
			<span>Nama layout</span>
			<input
				bind:this={input}
				bind:value={text}
				oninput={() => (replacing = false)}
				autocomplete="off"
				spellcheck="false"
			/>
		</label>
		{#if replacing}
			<p class="warning" role="alert">Ganti layout {name}?</p>
		{/if}
		<div class="actions">
			<button type="button" class="ghost" onclick={() => finish(false)}>Batal</button>
			<button type="submit" class="primary" disabled={!name}>
				{replacing ? 'Ganti' : 'Simpan'}
			</button>
		</div>
	</form>
</dialog>

<style>
	.dialog {
		width: min(380px, calc(100vw - 32px));
		padding: 18px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.dialog::backdrop {
		background: rgb(0 0 0 / 0.5);
	}
	.title {
		margin: 0 0 12px;
		font-size: 15px;
		font-weight: 600;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 4px;
		font-size: 12px;
		color: var(--dim);
	}
	.field input {
		padding: 6px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
		font-size: 13px;
	}
	.warning {
		margin: 8px 0 0;
		color: var(--warn);
		font-weight: 600;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 14px;
	}
	.ghost,
	.primary {
		padding: 7px 14px;
		border: 0;
		border-radius: 6px;
		font: inherit;
		cursor: pointer;
	}
	.ghost {
		background: none;
		color: var(--dim);
	}
	.ghost:hover {
		color: var(--text);
		background: var(--line);
	}
	.primary {
		background: var(--working);
		color: var(--bg);
		font-weight: 600;
	}
	.primary:disabled {
		opacity: 0.5;
		cursor: default;
	}
</style>
