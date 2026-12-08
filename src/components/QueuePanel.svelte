<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Cancel01Icon, PauseIcon, PlayIcon, PlusSignIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { gateUsage } from '../lib/gates';
	import { gb, memory } from '../lib/memory';
	import type { Limits } from '../lib/limits';
	import {
		aheadText,
		formTarget,
		loadLines,
		needsClose,
		queue,
		queueForm,
		queuePanelOpen,
		runningCount,
		leaseRows,
		scopeQueue,
		slotRows,
		specFromForm,
		type QueueRow
	} from '../lib/queue';
	import { active, openTab, prefs, views } from '../lib/stores';
	import { isLockedFav } from '../lib/favorites';
	import { FAV_LOCKED } from '../lib/menus';
	import OtherSessions from './OtherSessions.svelte';
	import MemoryChart from './MemoryChart.svelte';
	import LimitsForm from './LimitsForm.svelte';

	let now = $state(new Date());
	let limits = $state<Limits | null>(null);
	let editLimits = $state(false);
	let limitsError = $state('');
	let error = $state('');
	let busy = $state(false);
	let title = $state('');
	let prompt = $state('');
	let branch = $state('');
	let formError = $state('');
	let titleEl = $state<HTMLInputElement | null>(null);
	let panelEl = $state<HTMLElement | null>(null);
	/** Task whose space close is being confirmed. */
	let closing = $state<string | null>(null);

	// Elapsed times tick with the clock.
	$effect(() => {
		const t = setInterval(() => (now = new Date()), 30_000);
		return () => clearInterval(t);
	});

	/** Slots of every gate and leases, pushed by the gate on change. */
	const slotList = $derived($gateUsage ? slotRows($gateUsage.holders, $active) : []);
	const leaseList = $derived($gateUsage ? leaseRows($gateUsage.leases, $active, now.getTime()) : []);

	onMount(() => {
		api.limitsGet().then((l) => (limits = l)).catch((e) => (error = api.errorText(e)));
		panelEl?.focus();
		// Per-session load is sampled every 2 s only while someone looks at it.
		api.uiState('queuePanel', true);
		return () => api.uiState('queuePanel', false);
	});

	const scoped = $derived(scopeQueue($queue.tasks, $active, now, $queue.paused ? undefined : limits?.queueMaxActive));
	const rows = $derived(scoped.rows);
	const running = $derived(rows.filter((r) => r.group === 'running'));
	const queued = $derived(rows.filter((r) => r.group === 'queued'));
	const finished = $derived(rows.filter((r) => r.group === 'finished').slice(0, 10));
	const s = $derived($memory);
	const loads = $derived(s ? loadLines(s.sessions, $active) : []);
	const activeView = $derived($active ? ($views[$active] ?? null) : null);

	function close() {
		queuePanelOpen.set(false);
		queueForm.set(null);
	}

	async function setPaused(paused: boolean) {
		error = '';
		busy = true;
		try {
			await api.queuePause(paused);
		} catch (e) {
			error = api.errorText(e);
		} finally {
			busy = false;
		}
	}

	async function openForm() {
		const view = activeView;
		const ws = view?.focusedWorkspaceId;
		const target = view && ws ? formTarget(view, ws) : null;
		if (!target) {
			error = 'Buka space dulu: task memakai session dan folder space itu';
			return;
		}
		queueForm.set(target);
	}

	$effect(() => {
		if ($queueForm) tick().then(() => titleEl?.focus());
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		const target = $queueForm;
		if (!target) return;
		const r = specFromForm(target, { title, prompt, branch });
		if (!r.ok) {
			formError = r.error;
			return;
		}
		busy = true;
		formError = '';
		try {
			await api.queueAdd(r.spec);
			title = '';
			prompt = '';
			branch = '';
			queueForm.set(null);
		} catch (e) {
			formError = api.errorText(e);
		} finally {
			busy = false;
		}
	}

	async function cancel(id: string) {
		error = '';
		try {
			await api.queueCancel(id);
		} catch (e) {
			error = api.errorText(e);
		}
	}

	/** Session tab, then space, then the agent's pane. */
	async function focusTask(r: QueueRow) {
		const t = r.task;
		if (!t.workspaceId) return;
		openTab(t.spec.session);
		close();
		try {
			await api.herdrCall(t.spec.session, 'workspace.focus', { workspace_id: t.workspaceId });
			if (t.paneId) await api.herdrCall(t.spec.session, 'pane.focus', { pane_id: t.paneId });
		} catch (e) {
			console.error('focus task', e);
		}
	}

	/** Closes a never-ready agent's space (herdr `workspace.close`); its slot frees once the
	 * pane is gone. */
	async function closeSpace(r: QueueRow) {
		const t = r.task;
		closing = null;
		if (!t.workspaceId) return;
		error = '';
		const v = $views[t.spec.session];
		const ws = v?.workspaces.find((w) => w.id === t.workspaceId);
		if (ws && isLockedFav($prefs.favoriteSpaces, t.spec.session, v, ws)) {
			error = FAV_LOCKED;
			return;
		}
		try {
			await api.herdrCall(t.spec.session, 'workspace.close', { workspace_id: t.workspaceId });
		} catch (e) {
			error = api.errorText(e);
		}
	}

	async function saveLimits(l: Limits) {
		limitsError = '';
		try {
			await api.limitsSet(l);
			limits = l;
			editLimits = false;
		} catch (e) {
			limitsError = api.errorText(e);
		}
	}

	function onKey(e: KeyboardEvent) {
		if (e.key !== 'Escape') return;
		e.preventDefault();
		e.stopPropagation();
		if ($queueForm) queueForm.set(null);
		else if (editLimits) editLimits = false;
		else close();
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
	class="backdrop"
	aria-labelledby="queue-title"
	bind:this={panelEl}
	tabindex="-1"
	onkeydown={onKey}
>
	<div class="panel">
		<header class="head">
			<h1 id="queue-title">Antrian</h1>
			{#if s}<span class="level {s.level.toLowerCase()}">{s.level}</span>{/if}
			{#if $queue.paused}<span class="paused">dijeda</span>{/if}
			<span class="spacer"></span>
			<button class="ghost" disabled={busy} onclick={() => setPaused(!$queue.paused)}>
				<HugeiconsIcon icon={$queue.paused ? PlayIcon : PauseIcon} size={15} strokeWidth={1.8} />
				{$queue.paused ? 'Lanjutkan antrian' : 'Jeda antrian'}
			</button>
			<button class="primary" onclick={openForm} aria-expanded={!!$queueForm}>
				<HugeiconsIcon icon={PlusSignIcon} size={15} strokeWidth={1.8} />
				Task
			</button>
			<button class="close icon-btn" onclick={close} aria-label="Tutup" title="Tutup">
				<HugeiconsIcon icon={Cancel01Icon} size={18} strokeWidth={1.8} />
			</button>
		</header>

		{#if $queue.corrupt}
			<p class="error" role="alert">
				File antrian rusak — antrian dijeda. Data terakhir tetap dipakai; "Lanjutkan antrian" menulisnya ulang.
			</p>
		{/if}
		{#if error}<p class="error" role="alert">{error}</p>{/if}

		{#if $queueForm}
			<form class="card form" onsubmit={submit}>
				<span class="card-title">Tambahkan ke antrian</span>
				<p class="hint">
					Session {$queueForm.session} · {$queueForm.spaceLabel || 'space'} · {$queueForm.cwd}
				</p>
				<label><span>Judul</span><input bind:this={titleEl} bind:value={title} autocomplete="off" /></label>
				<label><span>Prompt</span><textarea bind:value={prompt} rows="4" spellcheck="false"></textarea></label>
				<label>
					<span>Branch worktree (opsional)</span>
					<input bind:value={branch} autocomplete="off" spellcheck="false" placeholder="kosong: space baru di folder ini" />
				</label>
				{#if formError}<p class="error" role="alert">{formError}</p>{/if}
				<div class="actions">
					<button type="button" class="ghost" onclick={() => queueForm.set(null)}>Batal</button>
					<button type="submit" class="primary" disabled={busy}>Masukkan antrian</button>
				</div>
			</form>
		{/if}

		<div class="cards">
			<div class="card">
				<div class="mem-head">
					<span class="card-title">Memori</span>
					{#if s}
						<span class="big">{gb(s.availMb)} GB</span><span class="dim">tersedia dari {gb(s.totalMb)} GB</span>
						<span class="swap">swap kosong {gb(s.swapFreeMb)} GB</span>
					{:else}
						<span class="dim">memori belum terbaca</span>
					{/if}
				</div>
				{#if limits}<MemoryChart {limits} />{/if}
				{#if loads.length > 0}
					<div class="loads">
						{#each loads as x (x.label)}
							<span>
								{#if x.sessions}<OtherSessions text={x.label} sessions={x.sessions} onJump={close} />{:else}<span class="dim">{x.label}</span>{/if}
								<span class="mono">{gb(x.rssMb)} GB</span>
							</span>
						{/each}
					</div>
				{/if}
			</div>

			{#if slotList.length > 0}
				<div class="card">
					<span class="card-title">Slot</span>
					<ul class="slots">
						{#each slotList as r (r.text)}
							<li class="mono">
								{#if r.other}<OtherSessions text={r.text} sessions={[{ session: r.other }]} onJump={close} />{:else}{r.text}{/if}
							</li>
						{/each}
					</ul>
				</div>
			{/if}

			{#if leaseList.length > 0}
				<div class="card">
					<span class="card-title">Lease</span>
					<ul class="slots">
						{#each leaseList as r (r.text)}
							<li class="mono">
								{#if r.other}<OtherSessions text={r.text} sessions={[{ session: r.other }]} onJump={close} />{:else}{r.text}{/if}
							</li>
						{/each}
					</ul>
				</div>
			{/if}

			<div class="card">
				<span class="card-title">Batas</span>
				{#if editLimits}
					<LimitsForm onSave={saveLimits} onBack={() => (editLimits = false)} error={limitsError} saveLabel="Simpan" backLabel="Batal" />
				{:else if limits}
					<dl class="limits">
						<div><dt>Maks task aktif</dt><dd>{limits.queueMaxActive}</dd></div>
						<div><dt>Min tersedia</dt><dd>{gb(limits.queueMinAvailMb)} GB</dd></div>
						<div><dt>Jarak peluncuran</dt><dd>{limits.queueGapS} s</dd></div>
					</dl>
					<button class="ghost small" onclick={() => (editLimits = true)}>Ubah batas</button>
				{/if}
			</div>
		</div>

		<h2>Berjalan · {running.length}</h2>
		{#if limits}<p class="hint">Slot task terpakai (semua sesi): {runningCount($queue.tasks)} dari {limits.queueMaxActive}</p>{/if}
		{#if running.length === 0 && !scoped.otherRunningText}<p class="hint">Belum ada task yang jalan</p>{/if}
		<ul class="rows">
			{#each running as r (r.task.id)}
				<li>
					<button class="row run" onclick={() => focusTask(r)} disabled={!r.task.workspaceId} title="Buka pane agent">
						<span class="dot {r.task.state.kind}" aria-hidden="true"></span>
						<span class="t">
							{r.task.spec.title}
							{#if r.task.message}<span class="note">{r.task.message}</span>{/if}
						</span>
						<span class="place">{r.place}</span>
						<span class="st">{r.status}</span>
					</button>
					{#if needsClose(r.task) && r.task.workspaceId}
						<div class="notready" role="status">
							{#if closing === r.task.id}
								<span>Tutup space ini? Agent di dalamnya ikut berhenti.</span>
								<button class="ghost small" onclick={() => (closing = null)}>Batal</button>
								<button class="danger small" onclick={() => closeSpace(r)}>Tutup space</button>
							{:else}
								<span>Agent belum siap — tutup space?</span>
								<button class="ghost small" onclick={() => (closing = r.task.id)}>Tutup space…</button>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ul>
		{#if scoped.otherRunningText}<p class="hint other"><OtherSessions text={scoped.otherRunningText} sessions={scoped.otherRunningSessions} onJump={close} /></p>{/if}

		<h2>Antre · {queued.length}</h2>
		{#if queued.length === 0 && !scoped.otherQueuedText}<p class="hint">Antrian kosong</p>{/if}
		<ul class="rows">
			{#each queued as r (r.task.id)}
				<li class="row queued">
					<span class="pos">{r.position}</span>
					<span class="t">{r.task.spec.title}</span>
					<span class="place">{r.place}</span>
					<span class="st">{$queue.paused ? 'dijeda' : r.status}{#if r.ahead > 0} {aheadText(r.ahead)}{/if}</span>
					<button class="ghost small" onclick={() => cancel(r.task.id)} aria-label="Batalkan {r.task.spec.title}">Batalkan</button>
				</li>
			{/each}
		</ul>
		{#if scoped.otherQueuedText}<p class="hint other"><OtherSessions text={scoped.otherQueuedText} sessions={scoped.otherQueuedSessions} onJump={close} /></p>{/if}

		{#if finished.length > 0}
			<h2>Selesai</h2>
			<ul class="rows">
				{#each finished as r (r.task.id)}
					<li class="row done">
						<span class="dot {r.task.state.kind}" aria-hidden="true"></span>
						<span class="t">{r.task.spec.title}</span>
						<span class="place">{r.place}</span>
						<span class="st" class:fail={r.task.state.kind === 'failed'}>{r.status}</span>
						{#if r.task.workspaceId}
							<button class="ghost small" onclick={() => focusTask(r)}>Buka space</button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</div>
</section>

<style>
	.backdrop {
		position: absolute;
		inset: 0;
		z-index: 11;
		overflow-y: auto;
		background: var(--bg);
		outline: 0;
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: 12px;
		max-width: 1100px;
		padding: 22px 26px;
	}
	.head {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 10px;
	}
	h1 {
		margin: 0;
		font-size: 22px;
		font-weight: 600;
	}
	.spacer {
		flex: 1;
	}
	.level,
	.paused {
		padding: 2px 8px;
		border: 1px solid currentColor;
		border-radius: 9px;
		font: 600 11px var(--mono);
	}
	.level.ok {
		color: var(--ok);
	}
	.level.tight,
	.paused {
		color: var(--warn);
	}
	.level.low {
		color: var(--low);
	}
	.level.critical {
		color: var(--crit);
	}
	button {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		height: 32px;
		padding: 0 14px;
		border-radius: 6px;
		font: 500 12.5px var(--sans);
		cursor: pointer;
	}
	button:disabled {
		opacity: 0.5;
		cursor: default;
	}
	button:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
	.ghost {
		border: 1px solid var(--line);
		background: var(--chrome);
		color: var(--text);
	}
	.primary {
		border: 1px solid var(--ok);
		background: var(--ok);
		color: #0b1410;
		font-weight: 600;
	}
	.small {
		height: 26px;
		padding: 0 10px;
		font-size: 12px;
	}
	.close {
		width: 32px;
		padding: 0;
		justify-content: center;
		border: 0;
		background: none;
		color: var(--dim);
	}
	.close:hover {
		background: var(--line);
		color: var(--text);
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
		gap: 16px;
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 14px 16px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		min-width: 0;
	}
	.card-title {
		font-weight: 600;
	}
	.mem-head {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 6px 14px;
	}
	.big {
		font: 600 20px var(--mono);
	}
	.dim {
		color: var(--dim);
	}
	.mono {
		font-family: var(--mono);
	}
	.swap {
		margin-left: auto;
		font: 12px var(--mono);
		color: var(--dim);
	}
	.loads {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
		gap: 8px;
		font-size: 12px;
	}
	.loads > span {
		display: flex;
		flex-direction: column;
		gap: 2px;
		overflow-wrap: anywhere;
	}
	.limits {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 10px;
		margin: 0;
	}
	.limits dt {
		color: var(--dim);
		font-size: 11.5px;
	}
	.limits dd {
		margin: 2px 0 0;
		font: 13px var(--mono);
	}
	.limits + button {
		align-self: flex-start;
	}
	h2 {
		margin: 10px 0 0;
		color: var(--dim);
		font: 600 10px var(--mono);
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.hint {
		margin: 0;
		color: var(--dim);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.error {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.rows {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.row {
		display: grid;
		grid-template-columns: 14px minmax(0, 1fr) minmax(0, 220px) auto;
		align-items: center;
		gap: 12px;
		width: 100%;
		height: auto;
		padding: 9px 12px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--chrome);
		color: var(--text);
		font: 13px var(--sans);
		text-align: left;
	}
	.row.queued {
		grid-template-columns: 14px minmax(0, 1fr) minmax(0, 220px) auto auto;
		background: none;
		border-style: dashed;
	}
	.row.done {
		grid-template-columns: 14px minmax(0, 1fr) minmax(0, 220px) auto auto;
		background: none;
	}
	.notready {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 8px;
		margin: 4px 0 0 26px;
		color: var(--warn);
		font-size: 12px;
	}
	.danger {
		border: 1px solid var(--crit);
		background: none;
		color: var(--crit);
	}
	.note {
		display: block;
		color: var(--warn);
		font-size: 12px;
	}
	button.row:hover:not(:disabled) {
		background: var(--tab-active);
	}
	button.row:disabled {
		opacity: 1;
	}
	/* Titles are never cut: they wrap. */
	.t {
		overflow-wrap: anywhere;
		white-space: normal;
	}
	.place {
		color: var(--dim);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.st {
		color: var(--dim);
		font: 12px var(--mono);
		overflow-wrap: anywhere;
	}
	.st.fail {
		color: var(--warn);
	}
	.pos {
		color: var(--dim);
		font: 600 11px var(--mono);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--dim);
	}
	.dot.active {
		background: var(--working);
	}
	.dot.launching {
		background: var(--warn);
	}
	.dot.done {
		background: var(--ok);
	}
	.dot.failed {
		background: var(--crit);
	}
	.form label {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.form label > span {
		color: var(--dim);
		font-size: 12px;
	}
	input,
	textarea {
		width: 100%;
		padding: 7px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--text);
		font: 13px var(--mono);
		resize: vertical;
	}
	input:focus-visible,
	textarea:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
	}
	@media (max-width: 640px) {
		.row,
		.row.queued,
		.row.done {
			grid-template-columns: 14px minmax(0, 1fr) auto;
		}
		.place {
			grid-column: 2 / -1;
		}
	}
	.slots {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 4px;
		font-size: 12px;
		overflow-wrap: anywhere;
	}
</style>
