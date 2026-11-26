<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { fsRead } from '../lib/api';
	import { lastActivePane, paneChoices, paneLabel, type PaneRef } from '../lib/last-pane';
	import { buildMention, FALLBACK_NOTICE, includeTooLarge, mentionPolicy, mentionRef, PLAIN_SHELL_NOTICE, popoverKey } from '../lib/mention';
	import { openPane } from '../lib/navigate';
	import { isWindows, mentionDraft, targetPane, toastSent, trySend, type MentionDraft } from '../lib/send';
	import { mentionFormat, mentionIncludeLines, openTabs, persistSoon, views, viewer } from '../lib/stores';
	import { normalizeEol } from '../lib/text-diff';
	import { toast } from '../lib/toast';
	import { addSent } from '../lib/viewer-state';

	let { draft }: { draft: MentionDraft } = $props();
	// Where focus was when Alt+K was pressed (viewer or tree); it goes back there on close.
	const restore = document.activeElement instanceof HTMLElement ? document.activeElement : null;

	const WIDTH = 440;
	let box: HTMLDivElement | undefined = $state();
	let area: HTMLTextAreaElement | undefined = $state();
	let boxH = $state(0);
	let detail = $state('');
	let error = $state('');
	let busy = $state(false);
	let winW = $state(window.innerWidth);
	let winH = $state(window.innerHeight);
	// Opening quietly; the closed-pane notice is shown only when something is sent.
	const closedFallback = !!$lastActivePane && !paneLabel($lastActivePane, $views);
	let target = $state<PaneRef | null>(targetPane(false));
	const initialTarget = target;

	const fmt = $derived($mentionFormat);
	const refInfo = $derived(mentionRef(draft.rel, draft.range, fmt, isWindows()));
	const ref = $derived(refInfo?.text ?? null);
	const targetPaneInfo = $derived(target ? $views[target.session]?.panes.find((p) => p.id === target!.paneId) : undefined);
	const choices = $derived(paneChoices($views, $openTabs));
	const label = $derived(target ? paneLabel(target, $views) : null);
	const policy = $derived(mentionPolicy(targetPaneInfo));
	const canInclude = $derived(!!draft.range && !draft.isDir);
	const left = $derived(Math.max(8, Math.min(draft.at.x, winW - WIDTH - 8)));
	const top = $derived(Math.max(8, Math.min(draft.at.y, winH - (boxH || 200) - 8)));
	const key = (r: PaneRef) => `${r.session}\n${r.paneId}`;

	function nextTarget() {
		if (choices.length === 0) return;
		const at = target ? choices.findIndex((c) => key(c) === key(target!)) : -1;
		target = choices[(at + 1) % choices.length];
	}

	function pick(e: Event) {
		const v = (e.currentTarget as HTMLSelectElement).value;
		target = choices.find((c) => key(c) === v) ?? target;
	}

	function close(refocus = true) {
		mentionDraft.set(null);
		if (refocus) restore?.focus();
	}

	/** The picked lines of the file as it is on disk now. */
	async function lines(): Promise<string | null> {
		if (!draft.range) return null;
		const c = await fsRead(draft.root, draft.rel);
		if (c.kind !== 'text') return null;
		const all = normalizeEol(c.text).split('\n');
		return all.slice(draft.range[0] - 1, draft.range[1]).join('\n');
	}

	async function send(asked: 'send' | 'insert') {
		if (busy || !target || ref === null) return;
		busy = true;
		error = '';
		// A plain shell only ever gets the reference typed in, never content or Enter.
		const p = policy;
		const mode = p.submit ? asked : 'insert';
		try {
			let include: { lang: string; text: string } | null = null;
			if (p.include && canInclude && $mentionIncludeLines) {
				const text = await lines();
				if (text !== null && includeTooLarge(text)) toast('Isi terlalu besar untuk dikirim (maks 64 KB)');
				else if (text !== null) include = { lang: draft.rel.split('.').pop() ?? '', text };
			}
			const out = buildMention({ ref, detail, include, mode, policy: p });
			const err = await trySend(target, out);
			if (err) {
				error = err;
				return;
			}
			const sentTo = target;
			if (refInfo?.fallback) toast(FALLBACK_NOTICE);
			if (closedFallback && sentTo === initialTarget) toast('Pane terakhir sudah tertutup, dikirim ke pane fokus');
			if (draft.range) viewer.update((s) => addSent(s, draft.root, draft.rel, draft.range!));
			if (mode === 'insert') {
				close(false);
				toastSent(sentTo);
				void openPane(sentTo);
			} else {
				close();
				toastSent(sentTo);
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	function trap(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			close();
			return;
		}
		if (popoverKey(e) === 'nextTarget') {
			e.preventDefault();
			e.stopPropagation();
			nextTarget();
			return;
		}
		if (e.key !== 'Tab' || e.ctrlKey || !box) return;
		const items = [...box.querySelectorAll<HTMLElement>('select, textarea, input, button')].filter((el) => !(el as HTMLButtonElement).disabled);
		if (items.length === 0) return;
		const at = items.indexOf(document.activeElement as HTMLElement);
		const next = e.shiftKey ? (at <= 0 ? items.length - 1 : at - 1) : at === items.length - 1 ? 0 : at + 1;
		e.preventDefault();
		items[next].focus();
	}

	function onKey(e: KeyboardEvent) {
		const act = popoverKey(e);
		if (!act) return;
		e.preventDefault();
		e.stopPropagation();
		if (act === 'cancel') close();
		else if (act === 'nextTarget') nextTarget();
		else void send(act);
	}

	function setInclude(on: boolean) {
		mentionIncludeLines.set(on);
		persistSoon();
	}

	onMount(() => {
		void tick().then(() => area?.focus());
	});
</script>

<svelte:window
	bind:innerWidth={winW}
	bind:innerHeight={winH}
	onpointerdown={(e) => box && !box.contains(e.target as Node) && close(false)}
/>

<div
	class="pop"
	bind:this={box}
	bind:clientHeight={boxH}
	style:left="{left}px"
	style:top="{top}px"
	style:width="{WIDTH}px"
	role="dialog"
	aria-label="Mention ke pane"
	tabindex="-1"
	onkeydown={trap}
>
	<div class="to">
		{#if target && label}
			<span class="dot s-{label.status}" aria-hidden="true"></span>
			<select aria-label="Pane tujuan" value={key(target)} onchange={pick}>
				{#each choices as c (key(c))}
					{@const l = paneLabel(c, $views)}
					<option value={key(c)}>{l?.name} — {l?.where}</option>
				{/each}
			</select>
		{:else}
			<span class="none">Belum ada pane aktif. Klik atau ketik di pane dulu.</span>
		{/if}
	</div>
	<code class="ref">{ref ?? 'Nama file tidak bisa dikutip dengan aman'}</code>
	<textarea
		bind:this={area}
		bind:value={detail}
		onkeydown={onKey}
		rows="3"
		placeholder="Detail…"
		aria-label="Detail"
	></textarea>
	{#if canInclude}
		<label class="inc" class:off={!policy.include} title={policy.include ? undefined : PLAIN_SHELL_NOTICE}>
			<input
				type="checkbox"
				checked={policy.include && $mentionIncludeLines}
				disabled={!policy.include}
				onchange={(e) => setInclude(e.currentTarget.checked)}
			/>
			Sertakan isi baris
		</label>
	{/if}
	{#if target && !policy.agent}
		<p class="warn" role="status">{canInclude ? `${PLAIN_SHELL_NOTICE}. ` : ''}Pane ini shell biasa — hanya referensi yang disisipkan, tanpa Enter.</p>
	{/if}
	{#if error}
		<p class="err" role="alert">{error}</p>
	{/if}
	<div class="foot">
		<span class="hint">{policy.submit ? 'Enter kirim (tanpa detail: hanya disisipkan) · Shift+Enter baris baru · Alt+Enter sisipkan' : 'Enter sisipkan'} · Ctrl+Tab ganti pane · Esc batal</span>
		<button class="go" disabled={!target || ref === null || busy} onclick={() => send(policy.submit ? 'send' : 'insert')}>{policy.submit ? 'Kirim' : 'Sisipkan'}</button>
	</div>
</div>

<style>
	.pop {
		position: fixed;
		z-index: 60;
		display: flex;
		flex-direction: column;
		gap: 8px;
		max-width: calc(100vw - 16px);
		padding: 10px;
		background: var(--chrome);
		border: 1px solid var(--line);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
		font-size: 12px;
		color: var(--text);
	}
	.to {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.to select {
		flex: 1;
		min-width: 0;
		font: inherit;
		color: inherit;
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: 4px;
		padding: 3px 4px;
	}
	.none {
		color: var(--warn);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--dim);
		flex-shrink: 0;
	}
	.dot.s-working {
		background: var(--warn);
	}
	.dot.s-blocked {
		background: #e06060;
	}
	.dot.s-idle,
	.dot.s-done {
		background: var(--ok);
	}
	.ref {
		font-family: var(--mono);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		padding: 4px 6px;
		background: var(--bg);
		border-radius: 4px;
	}
	textarea {
		resize: vertical;
		font: inherit;
		color: inherit;
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: 4px;
		padding: 6px;
	}
	.inc {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.inc.off {
		color: var(--dim);
	}
	.warn {
		margin: 0;
		color: var(--warn);
	}
	.err {
		margin: 0;
		color: #e08080;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.hint {
		color: var(--dim);
		font-size: 11px;
	}
	.go {
		font: inherit;
		color: inherit;
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: 4px;
		padding: 3px 12px;
		cursor: pointer;
	}
	.go:disabled {
		opacity: 0.45;
		cursor: default;
	}
</style>
