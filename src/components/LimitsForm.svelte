<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import { fromLimitsForm, toLimitsForm, type Limits, type LimitsForm } from '../lib/limits';

	let {
		onSave,
		onBack,
		error: saveError = '',
		saveLabel = 'Simpan dan lanjut',
		backLabel = 'Kembali'
	}: { onSave: (l: Limits) => void; onBack: () => void; error?: string; saveLabel?: string; backLabel?: string } =
		$props();

	let base = $state<Limits | null>(null);
	let f = $state<LimitsForm | null>(null);
	let error = $state('');
	let firstEl = $state<HTMLInputElement | null>(null);

	onMount(async () => {
		try {
			base = await api.limitsGet();
			f = toLimitsForm(base);
			queueMicrotask(() => firstEl?.focus());
		} catch (e) {
			error = api.errorText(e);
		}
	});

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!base || !f) return;
		const r = fromLimitsForm(base, f);
		if (r.ok) onSave(r.limits);
		else error = r.error;
		if (r.ok) error = '';
	}
</script>

<form class="form" onsubmit={submit}>
	{#if f}
		<label><span>Maks task aktif</span><input bind:this={firstEl} bind:value={f.queueMaxActive} inputmode="numeric" autocomplete="off" /></label>
		<label><span>Min RAM tersedia (GB)</span><input bind:value={f.queueMinAvail} inputmode="decimal" autocomplete="off" /></label>
		<label><span>Jarak peluncuran (detik)</span><input bind:value={f.queueGapS} inputmode="numeric" autocomplete="off" /></label>
		<label><span>Margin heavy (GB)</span><input bind:value={f.heavyMargin} inputmode="decimal" autocomplete="off" /></label>
		<label><span>Slot heavy</span><input bind:value={f.heavySlots} inputmode="numeric" autocomplete="off" /></label>
		<label><span>Slot browser</span><input bind:value={f.browserSlots} inputmode="numeric" autocomplete="off" /></label>
	{/if}
	{#if error || saveError}<p class="error" role="alert">{error || saveError}</p>{/if}
	<div class="actions">
		<button type="button" class="ghost" onclick={onBack}>{backLabel}</button>
		<button type="submit" class="primary" disabled={!f}>{saveLabel}</button>
	</div>
</form>

<style>
	.form {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	label {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		font-size: 12.5px;
		color: var(--dim);
	}
	input {
		width: 90px;
		padding: 5px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: 12.5px var(--mono);
		text-align: right;
	}
	input:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.error {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 4px;
	}
	button {
		height: 34px;
		padding: 0 14px;
		border-radius: 6px;
		font: 600 13px var(--sans);
		cursor: pointer;
	}
	.ghost {
		border: 1px solid var(--line);
		background: var(--bg);
		color: var(--text);
	}
	.primary {
		border: 1px solid var(--ok);
		background: var(--ok);
		color: #0b1410;
	}
	.primary:disabled {
		opacity: 0.5;
	}
	button:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
</style>
