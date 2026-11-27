<script lang="ts">
	import { onMount } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Copy01Icon } from '@hugeicons/core-free-icons';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import * as api from '../lib/api';
	import { toast } from '../lib/toast';
	import {
		STATUS_TEXT,
		canToggle,
		initialChecked,
		mergeChecked,
		planChanges,
		resultsById,
		showSnippet,
		type ChangeResult,
		type McpAgents
	} from '../lib/mcp-install';

	let { onClose }: { onClose: () => void } = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let data = $state<McpAgents | null>(null);
	let checked = $state<Record<string, boolean>>({});
	let results = $state<Record<string, ChangeResult>>({});
	let loadError = $state('');
	let busy = $state(false);
	let detecting = $state(false);
	let closed = false;

	const changes = $derived(data ? planChanges(data.agents, checked, data.blocked) : []);
	// The dialog's only live region.
	const live = $derived.by(() => {
		if (busy) return 'Menerapkan…';
		if (detecting) return 'Mendeteksi agent…';
		if (loadError) return loadError;
		const res = Object.values(results);
		if (res.length === 0) return '';
		const failed = res.filter((r) => !r.ok).length;
		return failed ? `${failed} dari ${res.length} perubahan gagal` : 'Semua perubahan berhasil';
	});

	async function detect() {
		loadError = '';
		detecting = true;
		try {
			const next = await api.mcpAgentsDetect();
			checked = data ? mergeChecked(data.agents, next.agents, checked) : initialChecked(next.agents);
			data = next;
		} catch (e) {
			loadError = api.errorText(e);
		} finally {
			detecting = false;
		}
	}

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		void detect();
		return () => {
			if (before?.isConnected) before.focus();
		};
	});

	function close() {
		if (closed || busy) return;
		closed = true;
		onClose();
	}

	async function apply() {
		if (busy || detecting || changes.length === 0) return;
		busy = true;
		results = {};
		try {
			const res = await api.mcpAgentsApply(changes);
			results = resultsById(res);
			busy = false;
			if (res.every((r) => r.ok)) {
				toast('MCP Adinverse Studio diperbarui');
				close();
				return;
			}
			await detect();
		} catch (e) {
			loadError = api.errorText(e);
		} finally {
			busy = false;
		}
	}

	async function copy(text: string) {
		try {
			await writeText(text);
			toast('Konfigurasi disalin');
		} catch {
			toast('Gagal menyalin');
		}
	}

	function onDialogCancel(e: Event) {
		e.preventDefault();
		close();
	}
</script>

<dialog bind:this={dialog} class="dialog ui-zoom" aria-labelledby="{uid}-title" aria-busy={busy || detecting} oncancel={onDialogCancel}>
	<h2 id="{uid}-title" class="title">Pasang MCP Adinverse Studio</h2>
	<p class="live" role="status">{live}</p>
	{#if data}
		<p class="cmd">Perintah: <code>{data.command} mcp</code></p>
		{#if data.note}<p class={data.blocked ? 'warning' : 'note'}>{data.note}</p>{/if}
		<ul class="list">
			{#each data.agents as a (a.id)}
				{@const r = results[a.id]}
				{@const rid = `${uid}-${a.id}`}
				<li class="row">
					<input
						id={rid}
						type="checkbox"
						disabled={busy || !canToggle(a, data.blocked)}
						aria-describedby="{rid}-status {rid}-detail {rid}-msg"
						bind:checked={checked[a.id]}
					/>
					<div class="info">
						<label for={rid} class="name">{a.label}</label>
						<span id="{rid}-status" class="status {a.status}">{STATUS_TEXT[a.status]}</span>
						<span id="{rid}-detail" class="detail" hidden={!a.detail}>{a.detail}</span>
						{#if a.error}<span class="err">{a.error}</span>{/if}
						<span id="{rid}-msg" class={r?.ok ? 'ok' : 'err'} hidden={!r}>{r?.message ?? ''}</span>
					</div>
					{#if showSnippet(a, r)}
						<button class="ghost copy" onclick={() => copy(a.snippet)} title="Salin konfigurasi">
							<HugeiconsIcon icon={Copy01Icon} size={16} strokeWidth={1.8} />
							Salin konfigurasi
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
	{#if loadError}<p class="warning">{loadError}</p>{/if}
	<div class="actions">
		<button class="ghost" onclick={close} disabled={busy}>Batal</button>
		<button class="primary" onclick={apply} disabled={busy || detecting || changes.length === 0}>
			{busy ? 'Menerapkan…' : 'Terapkan'}
		</button>
	</div>
</dialog>

<style>
	.dialog {
		width: min(560px, calc(100vw - 32px));
		max-height: calc(100vh - 48px);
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
	.live {
		margin: 0;
		color: var(--dim);
		font-size: 12px;
	}
	.live:not(:empty) {
		margin-bottom: 8px;
	}
	.cmd,
	.note {
		margin: 0 0 8px;
		color: var(--dim);
		font-size: 12px;
	}
	code,
	.detail {
		font-family: var(--mono);
		font-size: 12px;
	}
	.warning {
		margin: 0 0 8px;
		color: var(--warn);
		font-weight: 600;
	}
	.list {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: 55vh;
		overflow-y: auto;
	}
	.row {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 8px 0;
		border-top: 1px solid var(--line);
	}
	.row input {
		margin: 3px 0 0;
		accent-color: var(--ok);
	}
	.row input:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
	.info {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px 8px;
		flex: 1;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		cursor: pointer;
	}
	.status {
		font-size: 12px;
		color: var(--dim);
	}
	.status.installed {
		color: var(--ok);
	}
	.status.manual {
		color: var(--warn);
	}
	.detail,
	.err,
	.ok {
		flex-basis: 100%;
		font-size: 12px;
	}
	.detail {
		color: var(--dim);
	}
	.err {
		color: var(--danger);
	}
	.ok {
		color: var(--ok);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 14px;
	}
	.ghost {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 7px 12px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		cursor: pointer;
	}
	.ghost:hover:not(:disabled) {
		color: var(--text);
		background: var(--line);
	}
	.ghost:disabled {
		opacity: 0.6;
		cursor: default;
	}
	.copy {
		flex-shrink: 0;
		padding: 4px 8px;
		font-size: 12px;
	}
</style>
