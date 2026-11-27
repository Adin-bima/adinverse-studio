<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import * as api from '../lib/api';
	import { allState, colorFor, groupEntries, iconFor, inbox, kindName, openEntry, relTime } from '../lib/inbox';
	import { NO_SELECTION, pruneSelection, rangeSelect, selectedIn, toggleSelect, type Selection } from '../lib/space-select';
	import { askConfirm } from '../lib/menu-store';
	import { toast } from '../lib/toast';
	import { toLayout } from '../lib/uiscale';
	import { uiZoom } from '../lib/zoom';
	import type { InboxEntry } from '../lib/types';

	let { anchor, right, onClose }: { anchor: DOMRect; right: boolean; onClose: (refocus: boolean) => void } = $props();

	let panelEl = $state<HTMLElement | null>(null);
	let now = $state(new Date());
	const GROUP = 'inbox';
	const groups = $derived(groupEntries($inbox));
	/** Visual order: "Baru" then "Sebelumnya". */
	const order = $derived([...groups.fresh, ...groups.older].map((e) => e.id));
	let sel = $state<Selection>(NO_SELECTION);
	const picked = $derived(selectedIn(sel, GROUP, order));
	const pickedSet = $derived(new Set(picked));
	const pickedUnread = $derived(groups.fresh.filter((e) => pickedSet.has(e.id)).length);
	const pickedRead = $derived(picked.length - pickedUnread);
	const all = $derived(allState(order, picked));
	let allBox = $state<HTMLInputElement | null>(null);
	const unread = $derived($inbox.some((e) => !e.read));
	const style = $derived(
		`top:${toLayout(anchor.bottom + 4, $uiZoom)}px;max-height:${toLayout(window.innerHeight - anchor.bottom - 16, $uiZoom)}px;` +
			(right
				? `right:${toLayout(Math.max(8, window.innerWidth - anchor.right), $uiZoom)}px`
				: `left:${toLayout(Math.max(8, anchor.left), $uiZoom)}px`)
	);

	// Relative times refresh only while the panel exists.
	$effect(() => {
		const t = setInterval(() => (now = new Date()), 60_000);
		return () => clearInterval(t);
	});

	// Entries that vanish (deleted, capped) leave the selection.
	$effect(() => {
		const next = pruneSelection(sel, new Set(order));
		if (next !== sel) sel = next;
	});

	$effect(() => {
		if (allBox) allBox.indeterminate = all === 'some';
	});

	onMount(() => {
		(panelEl?.querySelector<HTMLElement>('.entry') ?? panelEl)?.focus();
		const down = (e: PointerEvent) => {
			const t = e.target as Element | null;
			if (!t || panelEl?.contains(t) || t.closest('[data-inbox-bell]') || t.closest('dialog')) return;
			onClose(false);
		};
		// The panel is anchored with position:fixed from a measured rect, so a resize
		// (window or zoom) would leave it stale: close instead of re-measuring.
		const resize = () => onClose(false);
		// Esc closes from anywhere, unless a dialog (confirm) owns the key.
		const esc = (e: KeyboardEvent) => {
			if (e.defaultPrevented || e.key !== 'Escape' || (e.target as Element | null)?.closest?.('dialog')) return;
			if (document.querySelector('dialog[open]')) return;
			e.preventDefault();
			onClose(true);
		};
		window.addEventListener('pointerdown', down, true);
		window.addEventListener('resize', resize);
		window.addEventListener('keydown', esc);
		return () => {
			window.removeEventListener('pointerdown', down, true);
			window.removeEventListener('resize', resize);
			window.removeEventListener('keydown', esc);
		};
	});

	// A zoom change moves the bell the same way.
	let zoomSeen = $uiZoom;
	$effect(() => {
		if ($uiZoom !== zoomSeen) onClose(false);
	});

	// Mirroring moves the bell to the other edge: the stored anchor no longer fits.
	let firstSide = true;
	$effect(() => {
		void right;
		if (firstSide) {
			firstSide = false;
			return;
		}
		onClose(false);
	});

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			onClose(true);
			return;
		}
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
		const els = [...(panelEl?.querySelectorAll<HTMLElement>('.entry') ?? [])];
		if (els.length === 0) return;
		e.preventDefault();
		const i = els.indexOf(document.activeElement as HTMLElement);
		const next =
			e.key === 'Home' ? 0 : e.key === 'End' ? els.length - 1 : e.key === 'ArrowDown' ? Math.min(els.length - 1, i + 1) : Math.max(0, i - 1);
		els[next].focus();
	}

	async function pick(e: InboxEntry) {
		if (!e.read) {
			try {
				await api.inboxMarkRead([e.id]);
			} catch (err) {
				toast(api.errorText(err));
			}
		}
		if (!e.target) return;
		if (await openEntry(e)) onClose(false);
	}

	function check(e: MouseEvent, id: string) {
		sel = e.shiftKey ? rangeSelect(sel, GROUP, order, id) : toggleSelect(sel, GROUP, id);
	}

	function toggleAll() {
		sel = all === 'all' ? NO_SELECTION : { group: GROUP, ids: [...order], anchor: order[0] ?? null, cursor: order[order.length - 1] ?? null };
	}

	async function bulk(run: () => Promise<unknown>) {
		try {
			await run();
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	const markPickedRead = () => bulk(() => api.inboxMarkRead(picked));
	const markPickedUnread = () => bulk(() => api.inboxMarkUnread(picked));

	async function deletePicked() {
		const ids = picked;
		const ok = await askConfirm({
			title: `Hapus ${ids.length} notifikasi?`,
			body: 'Notifikasi yang dipilih dihapus dari riwayat.',
			confirmLabel: 'Hapus',
			danger: true
		});
		if (!ok) return;
		await bulk(() => api.inboxDelete(ids));
		await tick();
		panelEl?.focus();
	}

	async function markAll() {
		try {
			await api.inboxMarkRead(null);
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	async function clearAll() {
		const ok = await askConfirm({
			title: 'Hapus semua notifikasi?',
			body: 'Riwayat notifikasi dikosongkan.',
			confirmLabel: 'Hapus semua',
			danger: true
		});
		if (!ok) return;
		try {
			await api.inboxClear();
		} catch (e) {
			toast(api.errorText(e));
		}
		await tick();
		panelEl?.focus();
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
	bind:this={panelEl}
	class="panel ui-zoom"
	role="dialog"
	aria-label="Notifikasi"
	tabindex="-1"
	{style}
	onkeydown={onKeydown}
>
	<header>
		<h2>Notifikasi</h2>
		<button class="act" disabled={!unread} onclick={markAll}>Tandai semua dibaca</button>
		<button class="act danger" disabled={$inbox.length === 0} onclick={clearAll}>Hapus semua</button>
	</header>
	{#if order.length === 0}
		<p class="empty">Belum ada notifikasi</p>
	{:else}
		<div class="bar">
			<label class="all">
				<input type="checkbox" bind:this={allBox} checked={all === 'all'} onchange={toggleAll} />
				<span>Pilih semua</span>
			</label>
			{#if picked.length > 0}
				<span class="bulk">
					<button class="act" disabled={pickedUnread === 0} onclick={markPickedRead}>Tandai dibaca ({pickedUnread})</button>
					<button class="act" disabled={pickedRead === 0} onclick={markPickedUnread}>Tandai belum dibaca ({pickedRead})</button>
					<button class="act danger" onclick={deletePicked}>Hapus ({picked.length})</button>
				</span>
			{/if}
		</div>
		<div class="scroll">
			{#each [{ label: 'Baru', list: groups.fresh }, { label: 'Sebelumnya', list: groups.older }] as g (g.label)}
				{#if g.list.length > 0}
					<h3>{g.label}</h3>
					<ul>
						{#each g.list as e (e.id)}
							<li class="row" class:unread={!e.read} class:checked={pickedSet.has(e.id)} style:--kind={colorFor(e.kind)}>
								<input
									type="checkbox"
									class="pick"
									aria-label={e.title}
									checked={pickedSet.has(e.id)}
									onclick={(ev) => check(ev, e.id)}
								/>
								<button
									class="entry"
									class:jump={!!e.target}
									aria-label={`${kindName(e.kind)}: ${e.title}${e.read ? '' : ' (belum dibaca)'}`}
									onclick={() => pick(e)}
								>
									<span class="icon" aria-hidden="true"><HugeiconsIcon icon={iconFor(e.kind)} size={16} strokeWidth={1.8} /></span>
									<span class="text">
										<span class="title">{e.title}</span>
										{#if e.body}<span class="body">{e.body}</span>{/if}
										{#if e.place}<span class="place">{e.place}</span>{/if}
									</span>
									<span class="when">{relTime(e.at, now)}</span>
									{#if !e.read}<span class="dot" aria-hidden="true"></span>{/if}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			{/each}
		</div>
	{/if}
</div>

<style>
	.panel {
		position: fixed;
		z-index: 60;
		width: 380px;
		max-width: calc(100vw - 16px);
		display: flex;
		flex-direction: column;
		background: var(--chrome);
		border: 1px solid var(--line);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
		color: var(--text);
	}
	header {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 10px;
		border-bottom: 1px solid var(--line);
		flex-shrink: 0;
	}
	h2 {
		margin: 0 auto 0 0;
		font-size: 13px;
		font-weight: 600;
	}
	.act {
		padding: 3px 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.act:hover:not(:disabled) {
		background: var(--line);
	}
	.act.danger {
		color: var(--danger);
	}
	.act:disabled {
		opacity: 0.45;
		cursor: default;
	}
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		padding: 6px 10px;
		border-bottom: 1px solid var(--line);
		flex-shrink: 0;
		font-size: 12px;
	}
	.all {
		display: flex;
		align-items: center;
		gap: 6px;
		cursor: pointer;
	}
	.bulk {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-left: auto;
	}
	.scroll {
		min-height: 0;
		overflow-y: auto;
		padding: 0 4px 4px;
	}
	h3 {
		margin: 8px 8px 2px;
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--dim);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: flex;
		align-items: flex-start;
		gap: 2px;
		border-left: 3px solid transparent;
		border-radius: 6px;
		padding-left: 4px;
		color: var(--dim);
	}
	.row.unread {
		border-left-color: var(--kind);
		background: color-mix(in srgb, var(--kind) 9%, transparent);
		color: var(--text);
	}
	.row.checked {
		background: var(--space-selected);
	}
	.pick {
		margin: 11px 4px 0 2px;
		flex-shrink: 0;
		cursor: pointer;
	}
	.entry {
		position: relative;
		display: flex;
		gap: 8px;
		flex: 1;
		min-width: 0;
		padding: 8px 8px 8px 4px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: default;
	}
	.entry.jump {
		cursor: pointer;
	}
	.entry:hover {
		background: var(--line);
	}
	.icon {
		color: var(--kind);
		padding-top: 1px;
		flex-shrink: 0;
	}
	.dot {
		position: absolute;
		top: 6px;
		right: 6px;
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--kind);
	}
	.unread .when {
		margin-right: 10px;
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
		flex: 1;
	}
	.title {
		font-weight: 400;
		overflow-wrap: anywhere;
	}
	.unread .title {
		font-weight: 700;
	}
	.body {
		font-size: 12px;
		color: inherit;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.place {
		font-size: 11px;
		color: var(--dim);
		overflow-wrap: anywhere;
	}
	.when {
		font-size: 11px;
		color: var(--dim);
		white-space: nowrap;
		flex-shrink: 0;
	}
	.empty {
		margin: 0;
		padding: 24px 12px;
		text-align: center;
		color: var(--dim);
	}
</style>
