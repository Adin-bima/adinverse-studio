<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import { jumpToAgent } from '../lib/navigate';
	import { views } from '../lib/stores';
	import ApprovalList from './ApprovalList.svelte';

	let { onClose }: { onClose: () => void } = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let entries = $state.raw<api.ApprovalEntry[]>([]);

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		let off = false;
		let unlisten: (() => void) | null = null;
		api.onApprovals((v) => (entries = v.approvals)).then((u) => (off ? u() : (unlisten = u)));
		api.approvalsList().then((l) => (entries = l), () => {});
		return () => {
			off = true;
			unlisten?.();
			if (before?.isConnected) before.focus();
		};
	});

	function focusPane(session: string, pane: string) {
		const p = $views[session]?.panes.find((x) => x.id === pane);
		if (!p) return;
		jumpToAgent({ session, workspaceId: p.workspaceId, paneId: pane });
		onClose();
	}
</script>

<dialog
	bind:this={dialog}
	class="dialog ui-zoom"
	aria-labelledby="{uid}-title"
	oncancel={(e) => {
		e.preventDefault();
		onClose();
	}}
	onclose={onClose}
>
	<h2 id="{uid}-title" class="title">Approval tim</h2>
	{#if entries.length === 0}
		<p class="empty">Tidak ada permintaan approval.</p>
	{:else}
		<ApprovalList {entries} onFocusPane={focusPane} />
	{/if}
	<div class="actions"><button type="button" class="ghost" onclick={onClose}>Tutup</button></div>
</dialog>

<style>
	.dialog {
		width: min(520px, calc(100vw - 32px));
		padding: 18px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		color: var(--text);
	}
	.dialog::backdrop {
		background: rgb(0 0 0 / 0.5);
	}
	.title {
		margin: 0 0 10px;
		font-size: 15px;
		font-weight: 600;
	}
	.empty {
		margin: 0;
		color: var(--dim);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		margin-top: 10px;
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
