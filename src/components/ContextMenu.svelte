<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowRight01Icon } from '@hugeicons/core-free-icons';
	import { closeMenu, menu, type OpenMenu } from '../lib/menu-store';
	import type { MenuItem } from '../lib/menus';
	import { toLayout, viewportRect } from '../lib/uiscale';
	import { uiZoom } from '../lib/zoom';

	type Item = Exclude<MenuItem, { id: 'sep' }>;
	/** One open menu panel: the root, then each open submenu. */
	type Level = { items: MenuItem[]; x: number; y: number; active: number };

	const GAP = 4;

	let levels = $state<Level[]>([]);
	let current: OpenMenu | null = null;
	let root = $state<HTMLDivElement | null>(null);
	const panels: HTMLElement[] = [];
	const buttons: HTMLElement[][] = [];

	const asItem = (i: MenuItem): Item | null => ('label' in i ? i : null);
	const enabled = (i: MenuItem | undefined) => !!i && 'label' in i && !i.disabled;

	$effect(() => {
		const m = $menu;
		const same = !!m && !!current && m.id === current.id;
		current = m;
		if (same) return;
		levels = m ? [{ items: m.model.items, x: m.at.x, y: m.at.y, active: -1 }] : [];
		if (m) openLevel(0, 'first');
	});

	/** Keeps a panel inside the window; a submenu flips left when there is no room right. */
	async function openLevel(li: number, focus: 'first' | 'none') {
		await tick();
		const panel = panels[li];
		if (!panel || !levels[li]) return;
		const r = viewportRect(panel);
		const lv = levels[li];
		let x = lv.x;
		if (li > 0) {
			const pb = buttons[li - 1]?.[levels[li - 1].active];
			const parent = pb && viewportRect(pb);
			if (parent) {
				x = parent.right + r.width + GAP <= window.innerWidth ? parent.right : parent.left - r.width;
				lv.y = parent.top - GAP;
			}
		}
		lv.x = Math.max(GAP, Math.min(x, window.innerWidth - r.width - GAP));
		lv.y = Math.max(GAP, Math.min(lv.y, window.innerHeight - r.height - GAP));
		if (focus === 'first') move(li, 0, 1);
		else panel.querySelector<HTMLElement>('[role="menu"]')?.focus();
	}

	/** Focuses the next enabled item from `from` in direction `dir`, wrapping. */
	function move(li: number, from: number, dir: 1 | -1) {
		const items = levels[li].items;
		const n = items.length;
		for (let k = 0; k < n; k++) {
			const i = (((from + dir * k) % n) + n) % n;
			if (enabled(items[i])) {
				focusItem(li, i);
				return;
			}
		}
		panels[li]?.querySelector<HTMLElement>('[role="menu"]')?.focus();
	}

	function focusItem(li: number, i: number) {
		levels[li].active = i;
		buttons[li]?.[i]?.focus();
	}

	function closeFrom(li: number) {
		if (levels.length > li) levels = levels.slice(0, li);
	}

	function openSub(li: number, i: number, focus: 'first' | 'none') {
		const item = asItem(levels[li].items[i]);
		if (!item?.children || item.disabled) return;
		closeFrom(li + 1);
		levels[li].active = i;
		const b = buttons[li]?.[i];
		const r = b && viewportRect(b);
		levels = [...levels, { items: item.children, x: r?.right ?? 0, y: r?.top ?? 0, active: -1 }];
		openLevel(li + 1, focus);
	}

	function dismiss(restoreFocus: boolean) {
		const m = current;
		closeMenu();
		if (restoreFocus) m?.returnFocus?.focus();
	}

	function pick(li: number, i: number) {
		const item = asItem(levels[li].items[i]);
		if (!item || item.disabled) return;
		if (item.children) {
			openSub(li, i, 'first');
			return;
		}
		const m = current;
		dismiss(true);
		m?.onPick(item.id);
	}

	function onKey(e: KeyboardEvent, li: number) {
		const lv = levels[li];
		let handled = true;
		switch (e.key) {
			case 'ArrowDown':
				move(li, lv.active + 1, 1);
				break;
			case 'ArrowUp':
				move(li, lv.active < 0 ? lv.items.length - 1 : lv.active - 1, -1);
				break;
			case 'Home':
				move(li, 0, 1);
				break;
			case 'End':
				move(li, lv.items.length - 1, -1);
				break;
			case 'ArrowRight':
				if (lv.active >= 0) openSub(li, lv.active, 'first');
				break;
			case 'ArrowLeft':
				if (li > 0) back(li);
				break;
			case 'Escape':
				if (li > 0) back(li);
				else dismiss(true);
				break;
			case 'Enter':
			case ' ':
				if (lv.active >= 0) pick(li, lv.active);
				break;
			case 'Tab':
				dismiss(true);
				break;
			default:
				handled = false;
		}
		// No key reaches app shortcuts or the terminal while the menu is open.
		e.stopPropagation();
		if (handled) e.preventDefault();
	}

	/** Closes submenu `li` and puts focus back on the item that opened it. */
	function back(li: number) {
		closeFrom(li);
		focusItem(li - 1, levels[li - 1].active);
	}

	function onHover(li: number, i: number) {
		if (!enabled(levels[li].items[i])) return;
		focusItem(li, i);
		if (asItem(levels[li].items[i])?.children) openSub(li, i, 'none');
		else closeFrom(li + 1);
	}

	function onWindowPointer(e: PointerEvent) {
		if ($menu && root && !root.contains(e.target as Node)) dismiss(false);
	}
</script>

<svelte:window
	onpointerdowncapture={onWindowPointer}
	onblur={() => $menu && dismiss(false)}
	onresize={() => $menu && dismiss(false)}
/>

{#if $menu}
	<!-- The layer only stops the browser's own context menu over the menu. -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div class="layer" bind:this={root} oncontextmenu={(e) => e.preventDefault()}>
		{#each levels as lv, li (li)}
			<div class="panel ui-zoom" bind:this={panels[li]} style:left="{toLayout(lv.x, $uiZoom)}px" style:top="{toLayout(lv.y, $uiZoom)}px">
				{#if li === 0 && $menu.model.header}
					<div class="head">
						<span class="title">{$menu.model.header.title}</span>
						{#if $menu.model.header.sub}<span class="sub">{$menu.model.header.sub}</span>{/if}
					</div>
				{/if}
				<ul
					role="menu"
					tabindex="-1"
					aria-label={li === 0 ? ($menu.model.header?.title ?? 'Menu') : undefined}
					onkeydown={(e) => onKey(e, li)}
				>
					{#each lv.items as raw, i (i)}
						{@const item = asItem(raw)}
						{#if !item}
							<li role="separator" class="sep"></li>
						{:else}
							<li role="none">
								<button
									bind:this={() => buttons[li]?.[i], (el) => ((buttons[li] ??= [])[i] = el)}
									role="menuitem"
									tabindex="-1"
									class="item"
									class:danger={item.danger}
									class:current={lv.active === i}
									title={item.title}
									aria-disabled={item.disabled ? 'true' : undefined}
									aria-haspopup={item.children ? 'menu' : undefined}
									aria-expanded={item.children ? levels.length > li + 1 && lv.active === i : undefined}
									onclick={() => pick(li, i)}
									onpointerenter={() => onHover(li, i)}
								>
									{#if item.icon}
										<HugeiconsIcon icon={item.icon} size={16} strokeWidth={1.8} />
									{/if}
									<span class="label">{item.label}</span>
									{#if item.shortcut}<span class="shortcut">{item.shortcut}</span>{/if}
									{#if item.children}
										<HugeiconsIcon icon={ArrowRight01Icon} size={16} strokeWidth={1.8} />
									{/if}
								</button>
							</li>
						{/if}
					{/each}
				</ul>
			</div>
		{/each}
	</div>
{/if}

<style>
	.layer {
		position: fixed;
		inset: 0 auto auto 0;
		z-index: 50;
	}
	.panel {
		position: fixed;
		min-width: 180px;
		max-width: min(320px, calc(100vw - 8px));
		max-height: calc(100vh - 8px);
		overflow-y: auto;
		padding: 4px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--chrome);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
	}
	.head {
		display: flex;
		flex-direction: column;
		padding: 4px 8px 6px;
		margin-bottom: 4px;
		border-bottom: 1px solid var(--line);
		overflow-wrap: anywhere;
	}
	.title {
		font-weight: 600;
	}
	.sub {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		outline: 0;
	}
	.sep {
		height: 1px;
		margin: 4px 6px;
		background: var(--line);
	}
	.item {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		padding: 5px 8px;
		border: 0;
		border-radius: 5px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.item.current,
	.item:focus-visible {
		background: var(--tab-active);
		outline: 0;
	}
	.item.danger {
		color: var(--danger);
	}
	.item[aria-disabled='true'] {
		color: var(--dim);
		opacity: 0.6;
		cursor: default;
	}
	.label {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.shortcut {
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
	}
</style>
