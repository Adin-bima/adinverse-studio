<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { AlarmClockIcon, MoreHorizontalIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { focusOrigin, reminderForm, reminderRows, reminders } from '../lib/reminders';
	import { toLayout, viewportRect } from '../lib/uiscale';
	import { uiZoom } from '../lib/zoom';

	let now = $state(new Date());
	let menu = $state<{ id: string; x: number; y: number; placed: boolean } | null>(null);
	let menuEl = $state<HTMLDivElement | null>(null);
	let trigger: HTMLElement | null = null;
	let listEl = $state<HTMLUListElement | null>(null);
	let error = $state('');

	// Row labels ("Hari ini", overdue) change with the clock.
	$effect(() => {
		const t = setInterval(() => (now = new Date()), 30_000);
		return () => clearInterval(t);
	});

	const rows = $derived(reminderRows($reminders, now));

	async function openMenu(id: string, opener: HTMLElement, at: { x: number; y: number } | null) {
		trigger = opener;
		let { x, y } = at ?? { x: 0, y: 0 };
		if (!at) {
			const rect = viewportRect(opener.closest('li') ?? opener);
			x = rect.left + 8;
			y = rect.bottom;
		}
		menu = { id, x, y, placed: false };
		await tick();
		if (!menuEl) return;
		// Keep the menu inside the window.
		const { width: w, height: h } = viewportRect(menuEl);
		menu = {
			id,
			x: Math.max(0, Math.min(x, window.innerWidth - w - 4)),
			y: Math.max(0, Math.min(y, window.innerHeight - h - 4)),
			placed: true
		};
		menuEl.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
	}

	function onContext(e: MouseEvent, id: string) {
		e.preventDefault();
		// The keyboard context-menu key reports 0,0.
		const keyboard = e.clientX === 0 && e.clientY === 0;
		void openMenu(id, e.currentTarget as HTMLElement, keyboard ? null : { x: e.clientX, y: e.clientY });
	}

	function closeMenu(restoreFocus: boolean) {
		menu = null;
		if (!restoreFocus) return;
		// A completed or deleted row takes its trigger with it; fall back to the list.
		if (trigger?.isConnected) trigger.focus();
		else listEl?.focus();
	}

	function onWindowKey(e: KeyboardEvent) {
		if (menu && e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			closeMenu(true);
		}
	}

	function onMenuKey(e: KeyboardEvent) {
		const items = Array.from(menuEl?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
		const i = items.indexOf(document.activeElement as HTMLElement);
		const target =
			e.key === 'ArrowDown'
				? items[(i + 1) % items.length]
				: e.key === 'ArrowUp'
					? items[(i - 1 + items.length) % items.length]
					: e.key === 'Home'
						? items[0]
						: e.key === 'End'
							? items.at(-1)
							: null;
		if (target) {
			e.preventDefault();
			target.focus();
		}
	}

	async function act(fn: () => Promise<unknown>) {
		closeMenu(false);
		error = '';
		try {
			await fn();
		} catch (e) {
			error = api.errorText(e);
		}
		// Back to the row's trigger once the list has updated; a removed row falls back to the list.
		await tick();
		if (trigger?.isConnected) trigger.focus();
		else listEl?.focus();
	}

	function pick(id: string) {
		const r = $reminders.find((x) => x.id === id);
		if (r) void focusOrigin(r);
	}
</script>

<svelte:window onclick={() => (menu = null)} onkeydown={onWindowKey} />

{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if rows.length > 0}
	<section class="reminders" aria-labelledby="reminders-title">
		<h2 id="reminders-title">Pengingat <span class="count">{rows.length}</span></h2>
		<ul bind:this={listEl} tabindex="-1">
			{#each rows as r (r.id)}
				<li>
					<button
						class="row"
						class:overdue={r.overdue}
						onclick={() => pick(r.id)}
						oncontextmenu={(e) => onContext(e, r.id)}
					>
						<HugeiconsIcon icon={AlarmClockIcon} size={14} strokeWidth={1.8} />
						<span class="text">
							<span class="msg">{r.text}</span>
							<span class="when">{r.when}</span>
						</span>
					</button>
					<button
						class="more icon-btn"
						aria-label="Aksi pengingat"
						aria-haspopup="menu"
						onclick={(e) => {
							e.stopPropagation();
							void openMenu(r.id, e.currentTarget, null);
						}}
					>
						<HugeiconsIcon icon={MoreHorizontalIcon} size={14} strokeWidth={1.8} />
					</button>
				</li>
			{/each}
		</ul>
	</section>
{/if}

{#if menu}
	{@const id = menu.id}
	<!-- svelte-ignore a11y_interactive_supports_focus -->
	<div
		bind:this={menuEl}
		class="menu"
		role="menu"
		tabindex="-1"
		style:left="{toLayout(menu.x, $uiZoom)}px"
		style:top="{toLayout(menu.y, $uiZoom)}px"
		style:visibility={menu.placed ? 'visible' : 'hidden'}
		onkeydown={onMenuKey}
	>
		<button role="menuitem" onclick={() => { closeMenu(true); reminderForm.set({ mode: 'edit', id }); }}>Ubah waktu…</button>
		<button role="menuitem" onclick={() => act(() => api.reminderSnooze(id, 10))}>Tunda 10 menit</button>
		<button role="menuitem" onclick={() => act(() => api.reminderComplete(id))}>Selesai</button>
		<button role="menuitem" onclick={() => act(() => api.reminderCancel(id))}>Hapus</button>
	</div>
{/if}

<style>
	.reminders {
		margin-top: 12px;
	}
	h2 {
		margin: 0 0 4px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
	}
	.count {
		font-family: var(--mono);
		font-weight: 400;
	}
	ul {
		outline: none;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: flex-start;
	}
	li .row {
		flex: 1;
		min-width: 0;
		width: auto;
	}
	.more {
		flex-shrink: 0;
		width: 24px;
		height: 24px;
		padding: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		cursor: pointer;
	}
	.more:hover,
	.more:focus-visible {
		color: var(--text);
		background: var(--line);
	}
	.row {
		display: flex;
		gap: 6px;
		align-items: flex-start;
		width: 100%;
		padding: 4px 6px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover {
		background: var(--line);
	}
	.row.overdue .when {
		color: var(--warn);
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.when {
		color: var(--dim);
		font-size: 12px;
	}
	.error {
		margin: 4px 6px;
		color: var(--warn);
		font-size: 12px;
	}
	.menu {
		position: fixed;
		z-index: 10;
		display: flex;
		flex-direction: column;
		min-width: 150px;
		padding: 4px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--bg);
		box-shadow: 0 4px 16px rgb(0 0 0 / 0.3);
	}
	.menu button {
		padding: 5px 10px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.menu button:hover {
		background: var(--line);
	}
</style>
