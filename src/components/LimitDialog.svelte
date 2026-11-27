<script lang="ts">
	import { onDestroy, onMount, untrack } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Alert02Icon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import {
		criticalText,
		dialogText,
		escapeAction,
		overrideSteps,
		overrideTarget,
		pendingLimits,
		removePending,
		viewAfterListChange,
		type Limits
	} from '../lib/limits';
	import LimitsForm from './LimitsForm.svelte';

	let mode = $state<'main' | 'override' | 'limits'>('main');
	let stepIdx = $state(0);
	let error = $state('');
	let busy = $state(false);
	let selectedId = $state<string | null>(null);
	let confirmId = $state<string | null>(null);
	let holdBtn = $state<HTMLButtonElement | null>(null);
	let box = $state<HTMLDivElement | null>(null);
	let opener: Element | null = null;

	// Newest waiter gives the reason; every held waiter is listed.
	const list = $derived($pendingLimits);
	const newest = $derived(list[list.length - 1]);
	const text = $derived(newest ? dialogText(newest) : null);
	const target = $derived(overrideTarget(list, mode === 'override' ? confirmId : selectedId));
	const steps = $derived(target ? overrideSteps(target) : (['confirm'] as const));

	onMount(() => {
		opener = document.activeElement;
		holdBtn?.focus();
	});
	onDestroy(() => {
		if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
	});

	// Only the list is tracked: reading mode here must not re-run the effect on every step.
	$effect(() => {
		const l = list;
		untrack(() => {
			const v = viewAfterListChange({ mode, stepIdx }, confirmId, l);
			if (v.mode !== mode) {
				mode = v.mode;
				stepIdx = v.stepIdx;
				queueMicrotask(() => holdBtn?.focus());
			}
		});
	});

	/** Sends one answer; the dialog keeps the waiter until the backend accepted it. */
	async function send(id: string, a: api.LimitAnswer): Promise<boolean> {
		try {
			await api.limitAnswer(id, a);
			return true;
		} catch (e) {
			error = api.errorText(e);
			return false;
		}
	}

	async function hold() {
		if (busy) return;
		busy = true;
		error = '';
		for (const e of [...list]) {
			if (await send(e.waiterId, 'hold')) pendingLimits.update((l) => removePending(l, e.waiterId));
		}
		busy = false;
	}

	function startOverride() {
		if (!target) return;
		confirmId = target.waiterId;
		stepIdx = 0;
		error = '';
		mode = 'override';
	}

	async function next() {
		if (stepIdx + 1 < steps.length) {
			stepIdx += 1;
			return;
		}
		if (!confirmId || busy) return;
		busy = true;
		error = '';
		const id = confirmId;
		if (await send(id, 'override')) {
			pendingLimits.update((l) => removePending(l, id));
			mode = 'main';
			stepIdx = 0;
			selectedId = null;
		}
		busy = false;
	}

	async function raise(l: Limits) {
		if (busy || list.length === 0) return;
		busy = true;
		error = '';
		// The backend clears every asked waiter, then asks again those still held.
		await send(list[0].waiterId, { raise: l });
		busy = false;
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			if (escapeAction(mode) === 'back') {
				mode = 'main';
				error = '';
				queueMicrotask(() => holdBtn?.focus());
			} else hold();
		} else if (e.key === 'Tab' && box) {
			const items = [...box.querySelectorAll<HTMLElement>('button, input')].filter((x) => !(x as HTMLButtonElement).disabled);
			if (items.length === 0) return;
			const first = items[0];
			const last = items[items.length - 1];
			if (e.shiftKey && document.activeElement === first) {
				e.preventDefault();
				last.focus();
			} else if (!e.shiftKey && document.activeElement === last) {
				e.preventDefault();
				first.focus();
			}
		}
	}
</script>

{#if newest && text}
	<div class="scrim">
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<div
			class="dialog ui-zoom"
			bind:this={box}
			role="alertdialog"
			aria-modal="true"
			aria-label={text.title}
			aria-describedby="limit-desc"
			tabindex="-1"
			onkeydown={onKeydown}
		>
			<div class="head">
				<span class="badge"><HugeiconsIcon icon={Alert02Icon} size={18} strokeWidth={1.8} /></span>
				<div class="copy">
					<span class="title">{text.title}</span>
					{#if mode === 'override'}
						<span class="body" id="limit-desc">
							{#if steps[stepIdx] === 'critical'}{criticalText(target ?? newest)}{:else}Jalankan {target?.label} sekarang meskipun batas tercapai? Ini hanya untuk sekali ini.{/if}
						</span>
					{:else if mode === 'limits'}
						<span class="body" id="limit-desc">Ubah batas, lalu perintah yang menunggu dievaluasi ulang.</span>
					{:else}
						<span class="body" id="limit-desc">{text.body}</span>
					{/if}
				</div>
			</div>

			{#if list.length > 1 && mode === 'main'}
				<fieldset class="waiting">
					<legend>Menunggu (pilih untuk "Lanjut sekali ini")</legend>
					{#each list as e (e.waiterId)}
						<label>
							<input
								type="radio"
								name="limit-target"
								checked={target?.waiterId === e.waiterId}
								onchange={() => (selectedId = e.waiterId)}
							/>
							<span>{e.label}</span>
						</label>
					{/each}
				</fieldset>
			{:else if list.length > 1 && mode === 'override'}
				<p class="more">{list.length - 1} lainnya tetap menunggu.</p>
			{/if}

			{#if mode === 'limits'}
				<LimitsForm onSave={raise} onBack={() => (mode = 'main')} {error} />
			{:else}
				<div class="mem">{text.memory}</div>
				{#if text.swapNote}<div class="swap">{text.swapNote}</div>{/if}
				{#if error}<p class="err" role="alert">{error}</p>{/if}
				<div class="actions">
					{#if mode === 'override'}
						<button class="ghost" onclick={() => (mode = 'main')} disabled={busy}>Batal</button>
						<button class="warn" onclick={next} disabled={busy}>{stepIdx + 1 < steps.length ? 'Lanjut' : 'Tetap jalankan'}</button>
					{:else}
						<button class="ghost" onclick={() => (mode = 'limits')} disabled={busy}>Naikkan batas…</button>
						<button class="warn" onclick={startOverride} disabled={busy}>Lanjut sekali ini</button>
						<button class="primary" bind:this={holdBtn} onclick={hold} disabled={busy}>Tahan dulu</button>
					{/if}
				</div>
			{/if}
		</div>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 50;
		display: flex;
		justify-content: center;
		align-items: flex-start;
		padding-top: 18vh;
		background: rgba(6, 9, 8, 0.55);
	}
	.dialog {
		box-sizing: border-box;
		width: min(500px, calc(100vw - 32px));
		max-height: 80vh;
		overflow: auto;
		padding: 22px;
		border: 1px solid #3a4640;
		border-radius: 12px;
		background: #1f2723;
		box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
		display: flex;
		flex-direction: column;
		gap: 14px;
	}
	.head {
		display: flex;
		gap: 12px;
		align-items: flex-start;
	}
	.badge {
		flex: none;
		width: 34px;
		height: 34px;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 8px;
		background: #3a3420;
		color: var(--warn);
	}
	.copy {
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
	}
	.title {
		font-weight: 600;
		font-size: 16px;
	}
	.body {
		color: #c3ccc7;
		line-height: 1.5;
		overflow-wrap: anywhere;
	}
	.waiting label {
		display: flex;
		gap: 8px;
		align-items: flex-start;
		cursor: pointer;
	}
	.more {
		margin: 0;
		color: var(--dim);
		font-size: 12.5px;
	}
	button:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.waiting {
		margin: 0;
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 8px 12px;
		color: var(--dim);
		font-size: 12.5px;
		line-height: 1.5;
		overflow-wrap: anywhere;
	}
	.mem {
		padding: 10px 12px;
		border-radius: 8px;
		background: var(--bg);
		font: 12px var(--mono);
		color: var(--dim);
	}
	.swap {
		padding: 8px 12px;
		border: 1px solid #2f7d5b;
		border-radius: 8px;
		background: #1d3329;
		font-size: 12.5px;
		color: #7fd9a9;
	}
	.err {
		margin: 0;
		color: var(--warn);
		font-size: 12px;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: 8px;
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
		font-weight: 500;
	}
	.warn {
		border: 1px solid var(--warn);
		background: transparent;
		color: var(--warn);
	}
	.primary {
		padding: 0 16px;
		border: 1px solid var(--ok);
		background: var(--ok);
		color: #0b1410;
	}
	button:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
</style>
