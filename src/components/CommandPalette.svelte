<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { rankItems, type PaletteItem } from '../lib/palette';

	let { items, onClose }: { items: PaletteItem[]; onClose: () => void } = $props();

	const uid = $props.id();
	const KIND_TEXT: Record<PaletteItem['kind'], string> = {
		space: 'Space',
		agent: 'Agent',
		session: 'Session',
		tab: 'Tab',
		action: 'Aksi'
	};

	let query = $state('');
	let index = $state(0);
	let input: HTMLInputElement;
	let list = $state<HTMLElement | null>(null);

	const results = $derived(rankItems(items, query));

	$effect(() => {
		// A new query starts at the top.
		query;
		index = 0;
	});
	// The item list can shrink while open (views change).
	$effect(() => {
		if (index >= results.length) index = Math.max(0, results.length - 1);
	});

	// Focus goes back only when closed without running an item: actions move focus themselves.
	let restoreFocus = true;

	onMount(() => {
		const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		input.focus();
		return () => {
			if (restoreFocus && before?.isConnected) before.focus();
		};
	});

	async function move(delta: number) {
		const n = results.length;
		if (!n) return;
		index = (index + delta + n) % n;
		await tick();
		list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
	}

	function pick(item: PaletteItem | undefined) {
		if (!item) return;
		restoreFocus = false;
		onClose();
		void Promise.resolve(item.run()).finally(focusTerminalIfLost);
	}

	/** An action that moves no focus (toggle sidebar, zoom) would leave it on the body. */
	async function focusTerminalIfLost() {
		await tick();
		if (document.activeElement && document.activeElement !== document.body) return;
		document.querySelector<HTMLElement>('.host:not([hidden]) .xterm-helper-textarea')?.focus();
	}

	// A press on the listbox itself is its scrollbar: let it drag, then refocus the input.
	function onDialogDown(e: MouseEvent) {
		if (e.target === input) return;
		if (e.target === list) {
			window.addEventListener('mouseup', () => input.focus(), { once: true });
			return;
		}
		e.preventDefault();
		input.focus();
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			move(1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			move(-1);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			pick(results[index]);
		} else if (e.key === 'Escape') {
			e.preventDefault();
			onClose();
		} else if (e.key === 'Tab') {
			e.preventDefault();
		}
	}
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onmousedown={(e) => e.target === e.currentTarget && onClose()}>
	<div
		class="dialog ui-zoom"
		role="dialog"
		aria-modal="true"
		aria-label="Palet perintah"
		tabindex="-1"
		onkeydown={onKeydown}
		onmousedown={onDialogDown}
	>
		<input
			bind:this={input}
			bind:value={query}
			class="query"
			type="text"
			role="combobox"
			aria-expanded="true"
			aria-controls="{uid}-list"
			aria-activedescendant={results[index] ? `${uid}-${index}` : undefined}
			aria-autocomplete="list"
			placeholder="Cari space, agent, atau aksi…"
			spellcheck="false"
			autocomplete="off"
		/>
		<div bind:this={list} id="{uid}-list" class="list" role="listbox" aria-label="Hasil">
			{#each results as item, i (item.id)}
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<div
					id="{uid}-{i}"
					class="row"
					class:sel={i === index}
					role="option"
					aria-selected={i === index}
					tabindex="-1"
					onmousemove={() => (index = i)}
					onclick={() => pick(item)}
				>
					<span class="kind">{KIND_TEXT[item.kind]}</span>
					<span class="text">
						<span class="title">{item.title}</span>
						{#if item.sub}<span class="sub">{item.sub}</span>{/if}
					</span>
				</div>
			{/each}
		</div>
		{#if results.length === 0}
			<p class="empty" role="status">Tidak ada yang cocok</p>
		{/if}
	</div>
</div>

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 60;
		display: flex;
		justify-content: center;
		align-items: flex-start;
		padding-top: 12vh;
		background: rgb(0 0 0 / 0.4);
	}
	.dialog {
		display: flex;
		flex-direction: column;
		width: min(560px, calc(100vw - 32px));
		max-height: 70vh;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--chrome);
		color: var(--text);
		overflow: hidden;
	}
	.query {
		padding: 12px 14px;
		border: 0;
		border-bottom: 1px solid var(--line);
		background: none;
		color: inherit;
		font: inherit;
		outline: none;
	}
	.query:focus-visible {
		box-shadow: inset 0 -2px 0 var(--working);
	}
	.list {
		overflow-y: auto;
		padding: 4px;
	}
	.row {
		display: flex;
		gap: 10px;
		align-items: baseline;
		padding: 7px 10px;
		border-radius: 6px;
		cursor: pointer;
		overflow-wrap: anywhere;
	}
	.row.sel {
		background: var(--line);
	}
	.kind {
		flex: 0 0 56px;
		color: var(--dim);
		font-size: 11px;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.sub {
		color: var(--dim);
		font-size: 12px;
	}
	.empty {
		margin: 0;
		padding: 14px;
		color: var(--dim);
		text-align: center;
	}
</style>
