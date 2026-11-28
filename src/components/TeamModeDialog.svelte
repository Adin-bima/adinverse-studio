<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import { allowWarnings, scopeFromForm, type ScopeForm } from '../lib/team-auto';
	import ScopeFields from './ScopeFields.svelte';

	let { team, onClose }: { team: api.Team; onClose: () => void } = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let check = $state.raw<api.AutoCheck | null>(null);
	let form = $state<ScopeForm>({ kind: 'plans', source: '', qaCheckMin: '30' });
	let error = $state('');
	let busy = $state(false);
	let done = $state<string[] | null>(null);

	const blocked = $derived(check === null || check.blockers.length > 0);
	const warnings = $derived(allowWarnings(check?.allow ?? [], form.kind));

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		api.teamAutoCheck(team.cwd).then(
			(c) => (check = c),
			(e) => (error = api.errorText(e))
		);
		return () => {
			if (before?.isConnected) before.focus();
		};
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		const r = scopeFromForm(form, team.kind, team.name);
		if (!r.ok) {
			error = r.error;
			return;
		}
		busy = true;
		error = '';
		try {
			const res = await api.teamSetMode(team.session, team.name, 'fullAuto', r.scope);
			if (res.warnings.length > 0) done = res.warnings;
			else onClose();
		} catch (err) {
			error = api.errorText(err);
		} finally {
			busy = false;
		}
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
	<h2 id="{uid}-title" class="title">Full auto: {team.name}</h2>
	{#if done}
		{#each done as w (w)}<p class="warn">{w}</p>{/each}
		<div class="actions"><button type="button" class="primary" onclick={onClose}>Tutup</button></div>
	{:else}
		<form onsubmit={submit}>
			{#if check && check.blockers.length > 0}
				<ul class="blockers" role="alert">
					{#each check.blockers as b (b)}<li>{b}</li>{/each}
				</ul>
			{/if}
			<ScopeFields bind:form teamKind={team.kind} name="{uid}-scope" />
			{#if check}
				<p class="hint">
					Tindakan yang jalan sendiri: {check.allow.length > 0 ? check.allow.join(', ') : 'tidak ada (semua lewat daftar approval)'}
				</p>
			{/if}
			{#each warnings as w (w)}<p class="warn">{w}</p>{/each}
			{#if error}<p class="error" role="alert">{error}</p>{/if}
			<div class="actions">
				<button type="button" class="ghost" onclick={onClose}>Batal</button>
				<button type="submit" class="primary" disabled={busy || blocked}>Aktifkan full auto</button>
			</div>
		</form>
	{/if}
</dialog>

<style>
	.dialog {
		width: min(480px, calc(100vw - 32px));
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
	form {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	.blockers {
		margin: 0;
		padding-left: 18px;
		color: var(--danger);
	}
	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--dim);
	}
	.warn {
		margin: 0;
		color: var(--warn);
	}
	.error {
		margin: 0;
		color: var(--danger);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 4px;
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
	.primary:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}
</style>
