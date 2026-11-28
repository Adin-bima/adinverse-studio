<script lang="ts">
	import { onMount } from 'svelte';
	import { getVersion } from '@tauri-apps/api/app';
	import * as api from '../lib/api';
	import { aboutLines, engineVersion, HERDR_URL } from '../lib/about';
	import type { Limits } from '../lib/limits';
	import { mcpInstallOpen } from '../lib/mcp-install';
	import { isLinux, needsRestart, normalizeRenderMode, normalizeSmoothScroll, normalizeTerminalRenderer, RENDER_MODES, SETTING_GROUPS, settingsModel, TERMINAL_RENDERERS } from '../lib/settings';
	import { active, prefs, renderModeAtLaunch, restartApp, updatePrefs, views } from '../lib/stores';
	import { uiZoom, viewerZoom, zoomBy, zoomPercent, ZOOM_MAX, ZOOM_MIN, type ZoomScope } from '../lib/zoom';
	import { reportLines } from '../lib/team-settings';
	import LimitsForm from './LimitsForm.svelte';
	import TeamSettingsForm from './TeamSettingsForm.svelte';
	import { refreshTeamFeature } from '../lib/studio-store';

	let { onClose }: { onClose: () => void } = $props();

	const uid = $props.id();
	let dialog: HTMLDialogElement;
	let closed = false;
	const sections = settingsModel(isLinux());
	const has = (row: string) => sections.some((s) => s.rows.includes(row));

	const mode = $derived(normalizeRenderMode($prefs.renderMode));
	const restart = $derived(needsRestart($prefs.renderMode, $renderModeAtLaunch));
	const termRenderer = $derived(normalizeTerminalRenderer($prefs.terminalRenderer));
	let autostart = $state<boolean | null>(null);
	let autostartError = $state('');
	let editLimits = $state(false);
	let limitsError = $state('');
	let limitsSaved = $state(false);
	let editTeam = $state(false);
	let teamReport = $state<string[]>([]);
	let restartError = $state('');
	let appVersion = $state('');
	const about = $derived(aboutLines(appVersion, engineVersion($views, $active)));

	function close() {
		if (closed) return;
		closed = true;
		onClose();
	}

	const ZOOM_ROWS: { scope: ZoomScope; row: string; label: string }[] = [
		{ scope: 'ui', row: 'ui-zoom', label: 'Zoom antarmuka' },
		{ scope: 'viewer', row: 'viewer-zoom', label: 'Zoom viewer' }
	];
	const zoomOf = (scope: ZoomScope) => (scope === 'ui' ? $uiZoom : $viewerZoom);

	/** The MCP dialog replaces this one (two modal dialogs never stack). */
	function openMcpInstall() {
		close();
		mcpInstallOpen.set(true);
	}

	function pickMode(id: string) {
		updatePrefs({ renderMode: id });
		api.trayRenderMode(id).catch(() => {});
	}

	async function toggleAutostart(e: Event) {
		const want = (e.currentTarget as HTMLInputElement).checked;
		autostartError = '';
		try {
			autostart = await api.autostartSet(want);
		} catch (err) {
			autostartError = api.errorText(err);
			autostart = !want;
		}
	}

	async function saveLimits(l: Limits) {
		limitsError = '';
		try {
			await api.limitsSet(l);
			editLimits = false;
			limitsSaved = true;
		} catch (e) {
			limitsError = api.errorText(e);
		}
	}

	function teamSaved(r: api.InstallReport, labels: Record<string, string>) {
		teamReport = reportLines(r, labels);
		void refreshTeamFeature();
		editTeam = false;
	}

	async function onRestart() {
		restartError = '';
		try {
			await restartApp();
		} catch (e) {
			restartError = api.errorText(e);
		}
	}

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		dialog.showModal();
		getVersion().then((v) => (appVersion = v), () => {});
		api.autostartGet().then(
			(v) => (autostart = v),
			(e) => (autostartError = api.errorText(e))
		);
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
		close();
	}}
	onclose={close}
>
	<h2 id="{uid}-title" class="title">Pengaturan</h2>

	<section aria-labelledby="{uid}-tampilan">
		<h3 id="{uid}-tampilan">Tampilan</h3>
		{#each ZOOM_ROWS.filter((z) => has(z.row)) as z (z.scope)}
			{@const f = zoomOf(z.scope)}
			<div class="zoom-row" role="group" aria-labelledby="{uid}-{z.row}">
				<span id="{uid}-{z.row}" class="zoom-label">{z.label}</span>
				<button class="ghost step" aria-label="{z.label}: perkecil" disabled={f <= ZOOM_MIN} onclick={() => zoomBy(z.scope, 'out')}>−</button>
				<output class="zoom-value" aria-live="polite">{zoomPercent(f)}%</output>
				<button class="ghost step" aria-label="{z.label}: perbesar" disabled={f >= ZOOM_MAX} onclick={() => zoomBy(z.scope, 'in')}>+</button>
				<button class="ghost" disabled={zoomPercent(f) === 100} onclick={() => zoomBy(z.scope, 'reset')}>Reset</button>
			</div>
		{/each}
		{#if has('terminal-renderer')}
			<fieldset class="group">
				<legend>{SETTING_GROUPS.terminalRenderer.title}</legend>
				<p class="desc">{SETTING_GROUPS.terminalRenderer.hint}</p>
				{#each TERMINAL_RENDERERS as r (r.id)}
					<label class="radio">
						<input type="radio" name="{uid}-term-renderer" value={r.id} checked={termRenderer === r.id} onchange={() => updatePrefs({ terminalRenderer: r.id })} />
						<span>{r.label}{#if r.hint}<small>{r.hint}</small>{/if}</span>
					</label>
				{/each}
			</fieldset>
		{/if}
		{#if has('smooth-scroll')}
			<label class="radio">
				<input type="checkbox" checked={normalizeSmoothScroll($prefs.smoothScroll)} onchange={(e) => updatePrefs({ smoothScroll: e.currentTarget.checked })} />
				<span>Scroll halus (Linux)<small>Animasi scroll WebKit; matikan agar scroll terasa langsung.</small></span>
			</label>
		{/if}
		{#if has('render-mode')}
			<fieldset class="group">
				<legend>{SETTING_GROUPS.renderMode.title}</legend>
				<p class="desc">{SETTING_GROUPS.renderMode.hint}</p>
				{#each RENDER_MODES as m (m.id)}
					<label class="radio">
						<input type="radio" name="{uid}-render" value={m.id} checked={mode === m.id} onchange={() => pickMode(m.id)} />
						<span>{m.label}{#if m.hint}<small>{m.hint}</small>{/if}</span>
					</label>
				{/each}
			</fieldset>
			{#if restart}
				<div class="banner" role="status">
					<span>Mulai ulang Adinverse Studio untuk menerapkan. Session dan agent tetap berjalan.</span>
					<button class="primary" onclick={onRestart}>Mulai ulang</button>
				</div>
				{#if restartError}<p class="error" role="alert">{restartError}</p>{/if}
			{/if}
		{/if}
	</section>

	<section aria-labelledby="{uid}-umum">
		<h3 id="{uid}-umum">Umum</h3>
		<label class="radio">
			<input type="checkbox" checked={autostart === true} disabled={autostart === null} onchange={toggleAutostart} />
			<span>Jalankan saat login</span>
		</label>
		{#if autostartError}<p class="error" role="alert">{autostartError}</p>{/if}
		<label class="radio">
			<input type="checkbox" checked={$prefs.formatOnSave === true} onchange={(e) => updatePrefs({ formatOnSave: e.currentTarget.checked })} />
			<span>Format saat simpan<small>Jalankan Prettier milik project sebelum file di editor disimpan.</small></span>
		</label>
	</section>

	<section aria-labelledby="{uid}-agent">
		<h3 id="{uid}-agent">Agent & MCP</h3>
		<button class="ghost" onclick={openMcpInstall}>Pasang MCP ke agent…</button>
	</section>

	<section aria-labelledby="{uid}-tim">
		<h3 id="{uid}-tim">Tim</h3>
		{#if editTeam}
			<TeamSettingsForm onSaved={teamSaved} onBack={() => (editTeam = false)} />
		{:else}
			<button class="ghost" onclick={() => ((editTeam = true), (teamReport = []))}>Atur tim…</button>
			{#if teamReport.length > 0}
				<ul class="report" role="status">
					{#each teamReport as line (line)}<li>{line}</li>{/each}
				</ul>
			{/if}
		{/if}
	</section>

	<section aria-labelledby="{uid}-memori">
		<h3 id="{uid}-memori">Batas memori</h3>
		{#if editLimits}
			<LimitsForm onSave={saveLimits} onBack={() => (editLimits = false)} error={limitsError} saveLabel="Simpan" backLabel="Batal" />
		{:else}
			<button class="ghost" onclick={() => ((editLimits = true), (limitsSaved = false))}>Ubah batas…</button>
			{#if limitsSaved}<span class="ok" role="status">Tersimpan</span>{/if}
		{/if}
	</section>

	<section aria-labelledby="{uid}-tentang">
		<h3 id="{uid}-tentang">Tentang</h3>
		<p class="desc">{about[0]}</p>
		<p class="desc">{about[1]} · <a href={HERDR_URL} onclick={(e) => (e.preventDefault(), api.openExternal(HERDR_URL).catch(() => {}))}>herdr.dev</a></p>
	</section>

	<div class="actions"><button class="ghost" onclick={close}>Tutup</button></div>
</dialog>

<style>
	.dialog {
		width: min(460px, calc(100vw - 32px));
		max-height: calc(100vh - 48px);
		padding: 18px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		color: var(--text);
		overflow: auto;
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
	section {
		padding: 10px 0;
		border-top: 1px solid var(--line);
	}
	h3 {
		margin: 0 0 8px;
		font-size: 12px;
		font-weight: 600;
		color: var(--dim);
	}
	.zoom-row {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-bottom: 8px;
	}
	.zoom-label {
		flex: 1;
	}
	.zoom-value {
		min-width: 44px;
		text-align: center;
		font-variant-numeric: tabular-nums;
	}
	.ghost.step {
		width: 28px;
		padding: 4px 0;
	}
	.group {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
		margin: 12px 0 0;
		padding: 12px 0 0;
		border: 0;
		border-top: 1px solid var(--line);
	}
	.group legend {
		padding: 0;
		font-size: 13px;
		font-weight: 600;
		color: var(--text);
	}
	.desc {
		margin: 0 0 2px;
		font-size: 11px;
		color: var(--dim);
	}
	.radio {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		cursor: pointer;
	}
	.radio small {
		display: block;
		font-size: 11px;
		color: var(--dim);
	}
	.banner {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 10px;
		padding: 8px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
	}
	.error {
		margin: 6px 0 0;
		color: var(--warn);
	}
	.ok {
		margin-left: 8px;
		color: var(--dim);
	}
	.report {
		margin: 8px 0 0;
		padding-left: 18px;
		font-size: 11px;
		color: var(--dim);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		margin-top: 8px;
	}
	.ghost,
	.primary {
		padding: 6px 12px;
		border: 0;
		border-radius: 6px;
		font: inherit;
		cursor: pointer;
	}
	.ghost {
		background: none;
		color: var(--dim);
		border: 1px solid var(--line);
	}
	.ghost:hover:not(:disabled) {
		color: var(--text);
		background: var(--line);
	}
	.ghost:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.primary {
		flex-shrink: 0;
		background: var(--working);
		color: var(--bg);
		font-weight: 600;
	}
</style>
