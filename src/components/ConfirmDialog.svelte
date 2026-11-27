<script lang="ts">
	import { onMount } from 'svelte';
	import { confirmBlocked } from '../lib/menu-store';

	let {
		title,
		body,
		detail,
		warning,
		status,
		confirmLabel,
		danger = false,
		checkbox,
		onConfirm,
		onCancel
	}: {
		title: string;
		body: string;
		/** Monospace line under the body, such as a full path. */
		detail?: string;
		/** Highlighted warning under the body. */
		warning?: string;
		/** Polite status line while a check is running. */
		status?: string;
		confirmLabel: string;
		danger?: boolean;
		checkbox?: { label: string; checked: boolean };
		onConfirm: (checked: boolean) => void;
		onCancel: () => void;
	} = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let cancelBtn: HTMLButtonElement;
	let checked = $state(false);
	let answered = false;

	function answer(ok: boolean) {
		if (answered) return;
		answered = true;
		if (ok) onConfirm(checked);
		else onCancel();
	}

	onMount(() => {
		checked = checkbox?.checked ?? false;
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		cancelBtn.focus();
		return () => {
			if (before?.isConnected) before.focus();
		};
	});

	// Esc fires `cancel`; the parent removes the dialog.
	function onDialogCancel(e: Event) {
		e.preventDefault();
		answer(false);
	}
</script>

<dialog
	bind:this={dialog}
	class="dialog ui-zoom"
	aria-labelledby="{uid}-title"
	aria-describedby="{uid}-body"
	oncancel={onDialogCancel}
	onclose={() => answer(false)}
>
	<h2 id="{uid}-title" class="title">{title}</h2>
	<p id="{uid}-body" class="body">{body}</p>
	{#if detail}<p class="detail">{detail}</p>{/if}
	<p class="status" role="status">{status ?? ''}</p>
	{#if warning}<p class="warning" role="alert">{warning}</p>{/if}
	{#if checkbox}
		<label class="check">
			<input type="checkbox" bind:checked />
			<span>{checkbox.label}</span>
		</label>
	{/if}
	<div class="actions">
		<button bind:this={cancelBtn} class="ghost" onclick={() => answer(false)}>Batal</button>
		<button class={danger ? 'danger' : 'primary'} disabled={confirmBlocked({ status })} onclick={() => answer(true)}>
			{confirmLabel}
		</button>
	</div>
</dialog>

<style>
	.dialog {
		width: min(440px, calc(100vw - 32px));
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
		margin: 0 0 8px;
		font-size: 15px;
		font-weight: 600;
	}
	.body {
		margin: 0 0 8px;
	}
	.detail {
		margin: 0 0 8px;
		padding: 6px 8px;
		border-radius: 6px;
		background: var(--bg);
		color: var(--dim);
		font-family: var(--mono);
		font-size: 12px;
		/* A bulk action lists one name or path per line. */
		white-space: pre-line;
		overflow-wrap: anywhere;
		max-height: 40vh;
		overflow-y: auto;
	}
	.status {
		margin: 0;
		color: var(--dim);
		font-size: 12px;
	}
	.status:not(:empty) {
		margin-bottom: 8px;
	}
	.warning {
		margin: 0 0 8px;
		color: var(--warn);
		font-weight: 600;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 4px 0 8px;
		cursor: pointer;
	}
	.check input {
		margin: 0;
		accent-color: var(--danger);
	}
	.check input:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 14px;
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
	.danger {
		padding: 7px 14px;
		border: 0;
		border-radius: 6px;
		background: var(--danger);
		color: var(--on-danger);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}
	.danger:hover {
		filter: brightness(1.08);
	}
	.danger:disabled,
	.primary:disabled {
		opacity: 0.5;
		cursor: not-allowed;
		filter: none;
	}
</style>
