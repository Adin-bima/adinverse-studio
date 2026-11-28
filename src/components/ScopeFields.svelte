<script lang="ts">
	import type { ScopeKind, TeamKind } from '../lib/api';
	import type { ScopeForm } from '../lib/team-auto';

	let { form = $bindable(), teamKind, name }: { form: ScopeForm; teamKind: TeamKind; name: string } = $props();
</script>

<fieldset class="scope">
	<legend>Lingkup kerja</legend>
	<label><input type="radio" {name} checked={form.kind === 'plans'} onchange={() => (form.kind = 'plans' as ScopeKind)} /> Daftar plan</label>
	{#if teamKind === 'epic'}
		<label><input type="radio" {name} checked={form.kind === 'epic'} onchange={() => (form.kind = 'epic' as ScopeKind)} /> Epic</label>
	{/if}
	<label><input type="radio" {name} checked={form.kind === 'query'} onchange={() => (form.kind = 'query' as ScopeKind)} /> Query tracker</label>
</fieldset>
{#if form.kind === 'plans'}
	<label class="field">
		<span>Satu path plan per baris (maks 50)</span>
		<textarea rows="4" bind:value={form.source} spellcheck="false"></textarea>
	</label>
{:else if form.kind === 'query'}
	<label class="field">
		<span>Query tracker</span>
		<input bind:value={form.source} autocomplete="off" spellcheck="false" />
	</label>
{:else}
	<label class="field">
		<span>Kunci epic (kosong = kunci tim)</span>
		<input bind:value={form.source} autocomplete="off" spellcheck="false" />
	</label>
{/if}
<label class="field inline">
	<span>Cek QA tiap</span>
	<input class="num" bind:value={form.qaCheckMin} inputmode="numeric" />
	<span>menit</span>
</label>

<style>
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
	.field.inline {
		flex-direction: row;
		align-items: center;
	}
	.field input,
	.field textarea {
		padding: 5px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: inherit;
	}
	.num {
		width: 64px;
	}
</style>
