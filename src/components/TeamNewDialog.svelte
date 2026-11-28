<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import {
		defaultSeniors,
		estimateGb,
		seniorChoices,
		teamNameHint,
		validateTeamNew,
		type TeamNewForm
	} from '../lib/team-new';
	import { allowWarnings, scopeFromForm, type ScopeForm } from '../lib/team-auto';
	import ScopeFields from './ScopeFields.svelte';

	let { session, cwd, onClose }: { session: string; cwd: string; onClose: () => void } = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let view = $state.raw<api.TeamSettingsView | null>(null);
	let kind = $state<api.TeamKind>('bebas');
	let epicKey = $state('');
	let teamName = $state('');
	let seniors = $state<string[]>([]);
	let error = $state('');
	let busy = $state(false);
	let auto = $state(false);
	let scope = $state<ScopeForm>({ kind: 'plans', source: '', qaCheckMin: '30' });
	let check = $state.raw<api.AutoCheck | null>(null);
	let checkError = $state('');

	$effect(() => {
		if (!auto) return;
		checkError = '';
		api.teamAutoCheck(cwd).then(
			(c) => (check = c),
			(e) => (checkError = api.errorText(e))
		);
	});
	const blockers = $derived(auto ? (check ? check.blockers : [checkError || 'Memeriksa folder…']) : []);
	const warnings = $derived(auto && check ? allowWarnings(check.allow, scope.kind) : []);

	const form = $derived<TeamNewForm>({ kind, epicKey, seniors, teamName });
	const choices = $derived(view ? seniorChoices(view) : []);
	const enabled = $derived(view?.settings.enabled === true);

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		api.teamSettingsGet().then(
			(v) => {
				view = v;
				seniors = defaultSeniors(kind, v);
			},
			(e) => (error = api.errorText(e))
		);
		return () => {
			if (before?.isConnected) before.focus();
		};
	});

	function pickKind(k: api.TeamKind) {
		kind = k;
		if (view) seniors = defaultSeniors(k, view);
	}

	function toggle(id: string, on: boolean) {
		seniors = on ? [...seniors, id] : seniors.filter((s) => s !== id);
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		const bad = validateTeamNew(form, view?.settings.manualSeniors === true);
		if (bad) {
			error = bad;
			return;
		}
		let scopeReq: api.ScopeReq | null = null;
		if (auto) {
			const r = scopeFromForm(scope, kind, epicKey.trim());
			if (!r.ok) {
				error = r.error;
				return;
			}
			scopeReq = r.scope;
		}
		busy = true;
		error = '';
		try {
			await api.teamCreate({
				kind,
				epicKey: kind === 'epic' ? epicKey.trim() : null,
				name: kind === 'bebas' ? teamName.trim() || null : null,
				seniors,
				session,
				cwd,
				mode: auto ? 'fullAuto' : 'manual',
				scope: scopeReq
			});
			onClose();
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
	<h2 id="{uid}-title" class="title">Tim baru</h2>
	<form onsubmit={submit}>
		<fieldset class="kinds">
			<legend>Jenis tim</legend>
			<label><input type="radio" name="{uid}-kind" checked={kind === 'bebas'} onchange={() => pickKind('bebas')} /> Bebas</label>
			<label><input type="radio" name="{uid}-kind" checked={kind === 'epic'} onchange={() => pickKind('epic')} /> Epic</label>
			<label><input type="radio" name="{uid}-kind" checked={kind === 'bugfix'} onchange={() => pickKind('bugfix')} /> Bugfix</label>
		</fieldset>
		{#if kind === 'epic'}
			<label class="field">
				<span>Kunci epic</span>
				<input bind:value={epicKey} autocomplete="off" spellcheck="false" />
			</label>
		{/if}
		{#if kind === 'bebas'}
			<label class="field">
				<span>Nama tim (opsional)</span>
				<input bind:value={teamName} autocomplete="off" spellcheck="false" />
			</label>
		{/if}
		<fieldset class="kinds">
			<legend>Mode</legend>
			<label><input type="radio" name="{uid}-mode" checked={!auto} onchange={() => (auto = false)} /> Manual</label>
			<label><input type="radio" name="{uid}-mode" checked={auto} onchange={() => (auto = true)} /> Full auto</label>
		</fieldset>
		{#if auto}
			{#if blockers.length > 0}
				<ul class="blockers" role="alert">{#each blockers as b (b)}<li>{b}</li>{/each}</ul>
			{/if}
			<ScopeFields bind:form={scope} teamKind={kind} name="{uid}-scope" />
			{#each warnings as w (w)}<p class="warn">{w}</p>{/each}
		{/if}
		{#if choices.length}
			<fieldset class="seniors">
				<legend>Senior</legend>
				{#each choices as c (c.id)}
					<label>
						<input
							type="checkbox"
							checked={seniors.includes(c.id)}
							onchange={(e) => toggle(c.id, e.currentTarget.checked)}
						/>
						{c.label}
					</label>
				{/each}
			</fieldset>
		{/if}
		{#if view && !enabled}
			<p class="warn">Fitur tim belum aktif. Aktifkan di Pengaturan → Tim.</p>
		{/if}
		<p class="hint">Nama tim: {teamNameHint(form)} · RAM {estimateGb(form)}</p>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		<div class="actions">
			<button type="button" class="ghost" onclick={onClose}>Batal</button>
			<button type="submit" class="primary" disabled={busy || !enabled || blockers.length > 0}>Buat tim</button>
		</div>
	</form>
</dialog>

<style>
	.dialog {
		width: min(440px, calc(100vw - 32px));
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
	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		padding: 0;
		margin-bottom: 4px;
		font-size: 12px;
		color: var(--dim);
	}
	label {
		display: flex;
		align-items: center;
		gap: 6px;
		cursor: pointer;
	}
	.field {
		flex-direction: column;
		align-items: stretch;
		gap: 3px;
		font-size: 12px;
		color: var(--dim);
	}
	.field input {
		padding: 5px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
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
		font-weight: 600;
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
