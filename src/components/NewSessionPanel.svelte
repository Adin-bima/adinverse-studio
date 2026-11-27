<script lang="ts">
	import { onMount } from 'svelte';
	import { homeDir } from '@tauri-apps/api/path';
	import { open as openDialog } from '@tauri-apps/plugin-dialog';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		Cancel01Icon,
		Folder01Icon,
		FolderOpenIcon,
		PlusSignIcon,
		StarIcon
	} from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { sortSessionsForPanel, toggleFavoriteSession } from '../lib/favorites';
	import {
		active,
		openTab,
		openTabs,
		panelOpen,
		prefs,
		refreshSessions,
		sessions,
		updatePrefs
	} from '../lib/stores';

	let loading = $state(true);
	let listError = $state('');
	let name = $state('');
	let folder = $state('');
	let formError = $state('');
	let creating = $state(false);
	let nameInput: HTMLInputElement;

	const available = $derived(
		sortSessionsForPanel(
			$sessions.filter((s) => !$openTabs.includes(s.name)),
			$prefs.favoriteSessions
		)
	);
	const favOf = (n: string) => $prefs.favoriteSessions.find((f) => f.name === n);

	function setAutoOpen(n: string, autoOpen: boolean) {
		updatePrefs({
			favoriteSessions: $prefs.favoriteSessions.map((f) => (f.name === n ? { ...f, autoOpen } : f))
		});
	}
	const canClose = $derived($openTabs.length > 0);

	// Mirrors the backend's validate_new_name so the message shows while typing.
	const nameProblem = $derived.by(() => {
		if (name === '') return '';
		if (!/^[a-z0-9-]+$/.test(name)) return 'Nama hanya boleh huruf kecil, angka, dan -';
		if (name.startsWith('-')) return 'Nama tidak boleh diawali -';
		if ($sessions.some((s) => s.name === name)) return 'Session dengan nama ini sudah ada';
		return '';
	});

	onMount(async () => {
		const activeDir = $sessions.find((s) => s.name === $active)?.dir;
		try {
			await refreshSessions();
		} catch (e) {
			listError = api.errorText(e);
		}
		loading = false;
		folder = $sessions.find((s) => s.name === $active)?.dir ?? activeDir ?? '';
		if (!folder) folder = await homeDir().catch(() => '');
		nameInput?.focus();
	});

	async function create(e: SubmitEvent) {
		e.preventDefault();
		formError = '';
		if (name === '') {
			formError = 'Nama wajib diisi';
			return;
		}
		if (nameProblem || folder.trim() === '') {
			formError = nameProblem || 'Folder awal wajib diisi';
			return;
		}
		creating = true;
		try {
			await api.createSession(name, folder.trim());
			await refreshSessions();
			openTab(name);
		} catch (err) {
			formError = api.errorText(err);
		} finally {
			creating = false;
		}
	}

	// Native folder picker, opened at the folder already typed (else home).
	async function pickFolder() {
		try {
			const picked = await openDialog({
				directory: true,
				multiple: false,
				defaultPath: folder.trim() || undefined,
				title: 'Pilih folder awal'
			});
			if (typeof picked === 'string') folder = picked;
		} catch (err) {
			formError = api.errorText(err);
		}
	}

	function close() {
		if (canClose) panelOpen.set(false);
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') close();
	}
</script>

<svelte:window onkeydown={onKey} />

<div class="backdrop">
	<section class="panel" aria-label="Session baru">
		{#if canClose}
			<button class="close icon-btn" onclick={close} aria-label="Tutup" title="Tutup">
				<HugeiconsIcon icon={Cancel01Icon} size={18} strokeWidth={1.8} />
			</button>
		{/if}

		<h2>Buka session yang sudah ada</h2>
		{#if loading}
			<p class="hint">Memuat daftar session…</p>
		{:else if listError}
			<p class="error">{listError}</p>
		{:else if available.length === 0}
			<p class="hint">Semua session sudah terbuka sebagai tab.</p>
		{:else}
			<ul class="list">
				{#each available as s (s.name)}
					<li>
						<button class="row" onclick={() => openTab(s.name)}>
							<span class="dot {s.status}"></span>
							<span class="row-text">
								<span class="row-name">{s.name}</span>
								<span class="row-dir">{s.dir}</span>
							</span>
							<span class="row-status">{s.status === 'running' ? 'running' : 'stopped'}</span>
						</button>
						<button
							class="star icon-btn"
							aria-pressed={!!favOf(s.name)}
							aria-label={favOf(s.name) ? `Hapus ${s.name} dari favorit` : `Favoritkan ${s.name}`}
							title={favOf(s.name) ? 'Hapus dari favorit' : 'Favoritkan'}
							onclick={() =>
								updatePrefs({ favoriteSessions: toggleFavoriteSession($prefs.favoriteSessions, s.name) })}
						>
							<HugeiconsIcon icon={StarIcon} size={16} strokeWidth={1.8} />
						</button>
						{#if favOf(s.name)}
							<label class="auto">
								<input
									type="checkbox"
									checked={favOf(s.name)?.autoOpen}
									onchange={(e) => setAutoOpen(s.name, e.currentTarget.checked)}
								/>
								Buka otomatis saat app start
							</label>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}

		<h2>Atau buat session baru</h2>
		<form class="form" onsubmit={create} novalidate>
			<label>
				<span>Nama</span>
				<input
					bind:this={nameInput}
					bind:value={name}
					placeholder="nama-session"
					autocomplete="off"
					spellcheck="false"
					aria-invalid={nameProblem !== ''}
				/>
			</label>
			{#if nameProblem}
				<p class="error">{nameProblem}</p>
			{/if}
			<div class="field">
				<label for="new-session-folder">Folder awal</label>
				<span class="with-icon">
					<HugeiconsIcon icon={Folder01Icon} size={16} strokeWidth={1.8} />
					<input id="new-session-folder" bind:value={folder} autocomplete="off" spellcheck="false" />
					<button
						type="button"
						class="icon-btn"
						onclick={pickFolder}
						aria-label="Pilih folder"
						title="Pilih folder"
					>
						<HugeiconsIcon icon={FolderOpenIcon} size={16} strokeWidth={1.8} />
					</button>
				</span>
			</div>
			{#if formError && formError !== nameProblem}
				<p class="error">{formError}</p>
			{/if}
			<button class="primary" type="submit" disabled={creating}>
				<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
				{creating ? 'Membuat…' : 'Buat session'}
			</button>
		</form>
	</section>
</div>

<style>
	.backdrop {
		position: absolute;
		inset: 0;
		z-index: 10;
		display: grid;
		place-items: start center;
		padding: 48px 16px;
		overflow-y: auto;
		background: rgb(18 22 20 / 0.92);
	}
	.panel {
		position: relative;
		width: min(560px, 100%);
		padding: 20px 24px 24px;
		background: var(--chrome);
		border: 1px solid var(--line);
		border-radius: 10px;
	}
	.close {
		position: absolute;
		top: 12px;
		right: 12px;
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.close:hover {
		background: var(--line);
		color: var(--text);
	}
	h2 {
		margin: 4px 0 10px;
		font-size: 14px;
		font-weight: 600;
	}
	h2 + .form,
	.list + h2,
	.hint + h2,
	.error + h2 {
		margin-top: 22px;
	}
	.list {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: 320px;
		overflow-y: auto;
		border: 1px solid var(--line);
		border-radius: 8px;
	}
	.list li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
	}
	.list li .row {
		flex: 1;
		width: auto;
		min-width: 0;
	}
	.star {
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		margin-right: 6px;
		padding: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.star[aria-pressed='true'] :global(path) {
		fill: currentColor;
	}
	.star:hover {
		background: var(--tab-active);
		color: var(--text);
	}
	.star[aria-pressed='true'] {
		color: var(--warn);
	}
	.auto {
		flex: 1 0 100%;
		flex-direction: row;
		align-items: center;
		gap: 8px;
		padding: 0 12px 8px 36px;
		color: var(--dim);
		font-size: 12px;
	}
	.list li + li {
		border-top: 1px solid var(--line);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		padding: 9px 12px;
		border: 0;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover,
	.row:focus-visible {
		background: var(--tab-active);
	}
	.row-text {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}
	.row-name {
		font-weight: 500;
		overflow-wrap: anywhere;
	}
	.row-dir {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		overflow-wrap: anywhere;
	}
	.row-status {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
	}
	.form {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	label > span:first-child,
	.field > label {
		color: var(--dim);
		font-size: 12px;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.with-icon > .icon-btn {
		flex-shrink: 0;
	}
	input {
		width: 100%;
		padding: 7px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font-family: var(--mono);
		font-size: 13px;
	}
	input:focus {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	input[aria-invalid='true'] {
		border-color: var(--warn);
	}
	.with-icon {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--dim);
	}
	.hint {
		margin: 0;
		color: var(--dim);
	}
	.error {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.primary {
		align-self: flex-start;
	}
</style>
