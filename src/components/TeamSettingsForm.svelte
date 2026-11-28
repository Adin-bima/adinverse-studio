<script lang="ts">
	import { onMount } from 'svelte';
	import * as api from '../lib/api';
	import { applyPreset, fromTeamForm, personaRows, presetLabel, toggleAllow, toTeamForm, type TeamForm } from '../lib/team-settings';
	import { askConfirm } from '../lib/menu-store';
	import FolderInput from './FolderInput.svelte';

	let { onSaved, onBack }: { onSaved: (r: api.InstallReport, labels: Record<string, string>) => void; onBack: () => void } = $props();

	const uid = $props.id();
	const PRESETS = [
		{ id: 'ringan', label: 'Ringan' },
		{ id: 'sedang', label: 'Sedang' },
		{ id: 'kuat', label: 'Kuat' }
	];
	const MODELS = [
		{ id: '', label: 'bawaan' },
		{ id: 'opus', label: 'opus' },
		{ id: 'sonnet', label: 'sonnet' },
		{ id: 'haiku', label: 'haiku' },
		{ id: 'inherit', label: 'ikut sesi' }
	];
	const LIMITS: { key: 'fe' | 'qa' | 'be' | 'product'; label: string }[] = [
		{ key: 'fe', label: 'Asisten FE' },
		{ key: 'qa', label: 'Asisten QA' },
		{ key: 'be', label: 'Asisten BE' },
		{ key: 'product', label: 'Asisten Product' }
	];

	let view = $state<api.TeamSettingsView | null>(null);
	let f = $state<TeamForm | null>(null);
	let error = $state('');
	let saving = $state(false);
	let newDir = $state('');
	let checks = $state<Record<number, api.StudioCheck | string>>({});

	const rows = $derived(view ? personaRows(view) : []);

	onMount(async () => {
		try {
			view = await api.teamSettingsGet();
			f = toTeamForm(view);
		} catch (e) {
			error = api.errorText(e);
		}
	});

	function addDir() {
		const p = newDir.trim();
		if (!f || p === '') return;
		if (f.dirs.some((d) => d.path === p)) {
			error = 'Config dir sudah ada di daftar';
			return;
		}
		error = '';
		f.dirs.push({ path: p, label: p, selected: true, exists: false });
		newDir = '';
	}

	async function check(i: number) {
		if (!f) return;
		const p = f.projects[i];
		if (p.repo.trim() === '') return;
		try {
			checks[i] = await api.studioCheck(p.repo.trim(), p.file);
		} catch (e) {
			checks[i] = api.errorText(e);
		}
	}

	let autos = $state<Record<number, api.AutoCheck | string>>({});
	async function loadAuto(i: number) {
		if (!f) return;
		const repo = f.projects[i]?.repo.trim();
		if (!repo) return;
		try {
			autos[i] = await api.teamAutoCheck(repo);
		} catch (e) {
			autos[i] = api.errorText(e);
		}
	}
	async function toggle(i: number, target: string, on: boolean) {
		if (!f) return;
		const r = toggleAllow(f, f.projects[i].repo, target, on);
		if (r.confirm) {
			const ok = await askConfirm({ title: 'Izinkan merge-release?', body: r.confirm, confirmLabel: 'Izinkan', danger: true });
			if (!ok) return;
		}
		f = r.form;
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!view || !f || saving) return;
		const r = fromTeamForm(f, view.settings);
		if (!r.ok) {
			error = r.error;
			return;
		}
		error = '';
		saving = true;
		try {
			const report = await api.teamSettingsSave(r.settings, r.heavySlots, r.browserSlots);
			onSaved(report, Object.fromEntries(f.dirs.map((d) => [d.path, d.label])));
		} catch (err) {
			error = api.errorText(err);
		} finally {
			saving = false;
		}
	}
</script>

<form class="form" onsubmit={submit}>
	{#if view && f}
		<label class="check"><input type="checkbox" bind:checked={f.enabled} /><span>Aktifkan tim persona</span></label>

		<fieldset>
			<legend>Preset</legend>
			<p class="desc">{presetLabel(view)}</p>
			<div class="chips">
				{#each PRESETS as p (p.id)}
					<button type="button" class="ghost" onclick={() => f && view && (f = applyPreset(f, view.presets[p.id]))}>
						{p.label}{view.suggested === p.id ? ' (disarankan)' : ''}
					</button>
				{/each}
			</div>
		</fieldset>

		<fieldset>
			<legend>Persona</legend>
			{#each rows as r (r.id)}
				<div class="persona" class:indent={r.indent}>
					<label class="check">
						<input type="checkbox" bind:checked={f.personas[r.id].enabled} />
						<span>{r.label}</span>
					</label>
					<select aria-label="Model {r.label}" bind:value={f.personas[r.id].model}>
						{#each MODELS as m (m.id)}<option value={m.id}>{m.label}</option>{/each}
					</select>
				</div>
			{/each}
		</fieldset>

		<fieldset>
			<legend>Batas</legend>
			{#each LIMITS as l (l.key)}
				<label class="num"><span>{l.label}</span><input bind:value={f.limits[l.key]} inputmode="numeric" autocomplete="off" /></label>
			{/each}
			<label class="num"><span>Total asisten bersamaan</span><input bind:value={f.total} inputmode="numeric" autocomplete="off" /></label>
			<label class="num"><span>Batas tim</span><input bind:value={f.teams} inputmode="numeric" autocomplete="off" /></label>
			<label class="num"><span>Slot heavy</span><input bind:value={f.heavy} inputmode="numeric" autocomplete="off" /></label>
			<label class="num"><span>Slot browser</span><input bind:value={f.browser} inputmode="numeric" autocomplete="off" /></label>
			<label class="check"><input type="checkbox" bind:checked={f.manualSeniors} /><span>Pilih senior manual saat membuat tim</span></label>
		</fieldset>

		<fieldset>
			<legend>Jalankan asisten sebagai</legend>
			{#each LIMITS as l (l.key)}
				<label class="num"
					><span>{l.label}</span>
					<select aria-label="Jalankan {l.label} sebagai" bind:value={f.modes[l.key]}>
						<option value="pane">Pane</option>
						<option value="subagent">Subagent</option>
					</select></label
				>
			{/each}
			<p class="desc">
				Pane: session sendiri, bisa diajak bicara, bisa punya worktree. Subagent: berjalan di dalam session senior, hemat RAM, tanpa pane dan worktree, tidak dihitung ke batas asisten.
			</p>
		</fieldset>

		<fieldset>
			<legend>Config dir Claude Code</legend>
			{#each f.dirs as d (d.path)}
				<label class="check">
					<input type="checkbox" bind:checked={d.selected} />
					<span>{d.label}{#if !d.exists}<small> tidak ada</small>{/if}</span>
				</label>
			{/each}
			<div class="add">
				<input aria-label="Path config dir" placeholder="/path/absolut/.claude" bind:value={newDir} autocomplete="off" />
				<button type="button" class="ghost" onclick={addDir}>Tambah dir…</button>
			</div>
		</fieldset>

		<fieldset>
			<legend>Project</legend>
			{#each f.projects as p, i (i)}
				<div class="project">
					<div class="field"><span>Repo</span><FolderInput bind:value={p.repo} id="{uid}-repo-{i}" /></div>
					<label class="field"><span>STUDIO.md (kosong = otomatis)</span><input class="wide" bind:value={p.file} autocomplete="off" /></label>
					<label class="field">
						<span>Config dir</span>
						<select class="wide" bind:value={p.configDir}>
							<option value="">(otomatis)</option>
							{#each f.dirs as d (d.path)}<option value={d.path}>{d.label}</option>{/each}
						</select>
					</label>
					<div class="row">
						<button type="button" class="ghost" onclick={() => check(i)}>Periksa</button>
						<button type="button" class="ghost" onclick={() => loadAuto(i)}>Izin full auto…</button>
						<button type="button" class="ghost" onclick={() => { f?.projects.splice(i, 1); delete checks[i]; }}>Hapus</button>
					</div>
					{#if autos[i] !== undefined}
						{@const a = autos[i]}
						<div role="status">
							{#if typeof a === 'string'}
								<p class="error">{a}</p>
							{:else}
								{#each a.targets as t (t)}
									<label class="chk">
										<input type="checkbox" checked={p.allow.includes(t)} onchange={(e) => toggle(i, t, e.currentTarget.checked)} />
										{t}
									</label>
								{/each}
								{#if a.targets.length === 0}<p class="desc">Tidak ada target di STUDIO.md</p>{/if}
								{#if a.suggested.length > 0}
									<p class="desc">Saran STUDIO.md: {a.suggested.join(', ')}</p>
									<button type="button" class="ghost" onclick={() => { if (f) for (const t of a.suggested) if (!p.allow.includes(t) && t !== 'merge-release') p.allow.push(t); }}>Pakai saran</button>
								{/if}
							{/if}
						</div>
					{/if}
					{#if checks[i] !== undefined}
						{@const c = checks[i]}
						<div role="status">
							{#if typeof c === 'string'}
								<p class="error">{c}</p>
							{:else}
								{#each c.errors as m (m)}<p class="error">{m}</p>{/each}
								{#each c.warnings as m (m)}<p class="warn">{m}</p>{/each}
								{#if c.errors.length === 0 && c.warnings.length === 0}<p class="desc">{c.path ? `Valid: ${c.path}` : 'STUDIO.md tidak ditemukan'}</p>{/if}
							{/if}
						</div>
					{/if}
				</div>
			{/each}
			<button type="button" class="ghost" onclick={() => f?.projects.push({ repo: '', file: '', configDir: '', allow: [] })}>Tambah project…</button>
		</fieldset>
	{/if}
	{#if error}<p class="error" role="alert">{error}</p>{/if}
	<div class="actions">
		<button type="button" class="ghost" onclick={onBack}>Batal</button>
		<button type="submit" class="primary" disabled={!f || saving}>{saving ? 'Memasang…' : 'Simpan'}</button>
	</div>
</form>

<style>
	.form {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	fieldset {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
		margin: 0;
		padding: 8px 0 0;
		border: 0;
		border-top: 1px solid var(--line);
	}
	legend {
		padding: 0;
		font-size: 12px;
		font-weight: 600;
		color: var(--dim);
	}
	.desc {
		margin: 0;
		font-size: 11px;
		color: var(--dim);
	}
	.chips,
	.row,
	.add {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12.5px;
		cursor: pointer;
	}
	small {
		color: var(--dim);
	}
	.persona {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.persona.indent {
		padding-left: 20px;
	}
	.num {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		font-size: 12.5px;
		color: var(--dim);
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 3px;
		font-size: 12px;
		color: var(--dim);
	}
	.chk {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.project {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding-bottom: 8px;
		border-bottom: 1px dashed var(--line);
	}
	input:not([type='checkbox']),
	select {
		padding: 5px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: 12.5px var(--mono);
	}
	.num input {
		width: 90px;
		text-align: right;
	}
	.add input,
	.wide {
		flex: 1;
		min-width: 0;
	}
	input:focus-visible,
	select:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.error {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
	}
	.warn {
		margin: 0;
		color: var(--dim);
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
