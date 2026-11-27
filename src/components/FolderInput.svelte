<script lang="ts">
	import { sep } from '@tauri-apps/api/path';
	import { completeDirs } from '../lib/api';
	import { splitPath, suggestKey, withTrailingSep } from '../lib/path-complete';

	let {
		value = $bindable(''),
		id
	}: {
		value: string;
		id: string;
	} = $props();

	const listId = `${id}-suggest`;
	let items = $state<string[]>([]);
	let index = $state(-1);
	let open = $state(false);
	let input: HTMLInputElement;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let seq = 0;

	const pathSep = (() => {
		try {
			return sep();
		} catch {
			return '/';
		}
	})();

	/** Suggestions follow typing only: a value set from outside (home, dialog) shows none. */
	function lookup() {
		clearTimeout(timer);
		const q = value;
		const mine = ++seq;
		timer = setTimeout(async () => {
			const found = await completeDirs(q).catch(() => [] as string[]);
			if (mine !== seq) return;
			// Hide the list when the only match is the folder already typed.
			items = found.length === 1 && found[0] === q ? [] : found;
			index = -1;
			open = items.length > 0;
		}, 120);
	}

	function close() {
		clearTimeout(timer);
		seq++;
		open = false;
		index = -1;
	}

	function accept(path: string, drill: boolean) {
		if (drill) {
			value = withTrailingSep(path, pathSep);
			lookup();
		} else {
			value = path;
			close();
		}
		input?.focus();
	}

	function onKeydown(e: KeyboardEvent) {
		const action = suggestKey(e.key, { items, index, open });
		if (!action) return;
		e.preventDefault();
		// Escape here must not also close the whole panel.
		e.stopPropagation();
		if (action.type === 'move') index = action.index;
		else if (action.type === 'accept') accept(action.path, action.drill);
		else close();
	}

	$effect(() => {
		if (!open || index < 0) return;
		document.getElementById(`${listId}-${index}`)?.scrollIntoView({ block: 'nearest' });
	});
</script>

<div class="wrap">
	<input
		bind:this={input}
		{id}
		bind:value
		oninput={lookup}
		onkeydown={onKeydown}
		onblur={close}
		autocomplete="off"
		spellcheck="false"
		role="combobox"
		aria-autocomplete="list"
		aria-expanded={open}
		aria-controls={listId}
		aria-activedescendant={open && index >= 0 ? `${listId}-${index}` : undefined}
	/>
	{#if open}
		<div class="pop">
			<ul class="list" id={listId} role="listbox" aria-label="Saran folder">
				{#each items as path, i (path)}
					{@const part = splitPath(path)}
					<li
						id="{listId}-{i}"
						role="option"
						aria-selected={i === index}
						class:active={i === index}
						onmousedown={(e) => {
							// Keep focus in the input so blur does not close the list first.
							e.preventDefault();
							accept(path, true);
						}}
						onmousemove={() => (index = i)}
					>
						<span class="parent">{part.parent}</span><span class="name">{part.name}</span>
					</li>
				{/each}
			</ul>
			<p class="keys">Tab masuk folder · Enter pilih · Esc tutup</p>
		</div>
	{/if}
</div>

<style>
	.wrap {
		position: relative;
		flex: 1;
		min-width: 0;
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
	.pop {
		position: absolute;
		top: calc(100% + 4px);
		left: 0;
		right: 0;
		z-index: 20;
		background: var(--chrome);
		border: 1px solid var(--line);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
		overflow: hidden;
	}
	.list {
		max-height: 240px;
		margin: 0;
		padding: 4px;
		overflow-y: auto;
		list-style: none;
	}
	li {
		padding: 5px 8px;
		border-radius: 4px;
		font: 13px var(--mono);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		cursor: pointer;
	}
	li.active {
		background: var(--bg);
		outline: 1px solid var(--line);
	}
	.parent {
		color: var(--dim);
	}
	.name {
		color: var(--text);
	}
	.keys {
		margin: 0;
		padding: 4px 10px;
		border-top: 1px solid var(--line);
		color: var(--dim);
		font-size: 11px;
	}
</style>
