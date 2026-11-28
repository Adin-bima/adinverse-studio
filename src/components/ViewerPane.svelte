<script lang="ts">
	import { tick } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Cancel01Icon, LayoutTwoColumnIcon, SidebarRightIcon } from '@hugeicons/core-free-icons';
	import { openInExternalEditor, revealInFileManager } from '../lib/api';
	import { isMentionKey } from '../lib/mention';
import { viewerContentMenu } from '../lib/menus';
import { askConfirm, menuPoint, openMenu as openContextMenu } from '../lib/menu-store';
	import { canEdit, editKey, edits, endEdit, isDirtyKey, startEdit, viewFor } from '../lib/edit-session';
	import { mentionRange } from '../lib/selection';
	import { mentionDraft, sendPathToFocusedPane, type MentionDraft } from '../lib/send';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import { copyPath, copyText, joinPath } from '../lib/explorer';
	import { loadTableView } from '../lib/lazy';
	import { toast } from '../lib/toast';
	import { uiZoom, zoomBy } from '../lib/zoom';
	import { toLayout, viewportRect } from '../lib/uiscale';
	import { setViewerLayout, toggleViewer, viewer } from '../lib/stores';
	import {
		activateTab,
		closeTab,
		focusGroup,
		openFile,
		openOtherSide,
		setMode,
		setScroll,
		toggleSplit,
		isRawable,
		type ViewerGroup
	} from '../lib/viewer-state';
	import CodeView from './CodeView.svelte';
	import MarkdownView from './MarkdownView.svelte';
	import PathHeader from './PathHeader.svelte';

	let {
		gi,
		group,
		focused,
		onTabDrag
	}: { gi: number; group: ViewerGroup; focused: boolean; onTabDrag?: (ti: number, e: PointerEvent) => void } = $props();

	const tab = $derived(group.tabs[group.active] ?? null);
	const editingTab = $derived(!!tab && !!$edits[editKey(tab.root, tab.rel)]);
	/** The Markdown view draws this tab; an edited Markdown tab is drawn by CodeView instead. */
	const isMd = $derived(!!tab && viewFor(tab.mode, editingTab) === 'markdown');
	const base = (rel: string) => rel.split('/').pop() ?? rel;
	let picked = $state<[number, number] | null>(null);
	let mdView = $state<ReturnType<typeof MarkdownView> | null>(null);
	let codeView = $state<ReturnType<typeof CodeView> | null>(null);
	let tableView = $state<{
		hasSelection: () => boolean;
		copySelection: () => Promise<void>;
		mentionInfo: () => NonNullable<MentionDraft['table']> | null;
		pointAtSelection: () => { x: number; y: number } | null;
	} | null>(null);
	let paneEl: HTMLDivElement | undefined = $state();
	let editInfo = $state({ editable: false, prettier: false });
	const dirtyTab = $derived(!!tab && isDirtyKey($edits, tab.root, tab.rel));

	/** Asks before unsaved edits of `t` are thrown away; true when there are none or the user agrees. */
	async function okToDiscard(t: { root: string; rel: string }): Promise<boolean> {
		if (!isDirtyKey($edits, t.root, t.rel)) return true;
		const ok = await askConfirm({
			title: 'Buang perubahan?',
			body: `${base(t.rel)} punya perubahan yang belum disimpan.`,
			confirmLabel: 'Buang',
			danger: true
		});
		return !!ok;
	}

	async function closeAt(ti: number) {
		const t = group.tabs[ti];
		if (!t || !(await okToDiscard(t))) return;
		endEdit(editKey(t.root, t.rel));
		const at = group.tabs.findIndex((x) => x.root === t.root && x.rel === t.rel);
		if (at >= 0) viewer.update((s) => closeTab(s, gi as 0 | 1, at));
	}

	async function stopEditing() {
		if (!tab || !(await okToDiscard(tab))) return;
		endEdit(editKey(tab.root, tab.rel));
	}
	let menu = $state<{ x: number; y: number; ti: number } | null>(null);
	let tabEls: Record<number, HTMLElement | undefined> = $state({});
	let menuEl: HTMLDivElement | undefined = $state();

	$effect(() => {
		void tab?.root;
		void tab?.rel;
		picked = null;
	});

	function split() {
		if ($viewer.groups.length >= 2) setViewerLayout(toggleSplit);
		else viewer.update((s) => openOtherSide(s, gi as 0 | 1, group.active));
	}

	async function openMenu(e: MouseEvent, ti: number) {
		e.preventDefault();
		menu = { x: e.clientX, y: e.clientY, ti };
		await tick();
		if (menuEl) {
			const r = viewportRect(menuEl);
			menu = {
				x: Math.max(4, Math.min(e.clientX, window.innerWidth - r.width - 4)),
				y: Math.max(4, Math.min(e.clientY, window.innerHeight - r.height - 4)),
				ti
			};
		}
		menuEl?.querySelector<HTMLElement>('button')?.focus();
	}

	function run(action: (root: string, rel: string, ti: number) => void) {
		const m = menu;
		menu = null;
		const t = m && group.tabs[m.ti];
		if (m && t) action(t.root, t.rel, m.ti);
	}

	const items: { label: string; act: (root: string, rel: string, ti: number) => void }[] = $derived([
		{ label: 'Buka di sisi lain', act: (_r, _l, ti) => viewer.update((s) => openOtherSide(s, gi as 0 | 1, ti)) },
		{ label: 'Salin path', act: (r, l) => copyPath(joinPath(r, l)) },
		{
			label: 'Salin path relatif',
			act: async (_r, l) => toast((await copyText(l)) ? 'Path disalin' : 'Gagal menyalin path')
		},
		{ label: 'Buka di editor eksternal', act: (r, l) => void openInExternalEditor(r, l) },
		{ label: 'Tampilkan di file manager', act: (r, l) => void revealInFileManager(r, l) },
		{
			label: 'Mention ke agent',
			act: (r, l, ti) => {
				const box = tabEls[ti]?.getBoundingClientRect();
				mentionDraft.set({ root: r, rel: l, range: null, isDir: false, at: { x: box?.left ?? 0, y: (box?.bottom ?? 0) + 4 } });
			}
		},
		{ label: 'Kirim path ke pane fokus', act: (r, l) => void sendPathToFocusedPane(r, l) },
		...($viewer.groups.length > 1
			? [
					{
						label: $viewer.split === 'row' ? 'Pisah atas/bawah' : 'Pisah kiri/kanan',
						act: () => setViewerLayout(toggleSplit)
					}
				]
			: []),
		{ label: 'Reset zoom viewer', act: () => void zoomBy('viewer', 'reset') },
		{ label: 'Tutup', act: (_r, _l, ti) => void closeAt(ti) }
	]);

	function menuKey(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			const ti = menu?.ti ?? group.active;
			menu = null;
			tick().then(() => tabEls[ti]?.focus());
			return;
		}
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
		e.preventDefault();
		const btns = [...(menuEl?.querySelectorAll<HTMLElement>('button') ?? [])];
		const at = btns.indexOf(document.activeElement as HTMLElement);
		const next = (at + (e.key === 'ArrowDown' ? 1 : -1) + btns.length) % btns.length;
		btns[next]?.focus();
	}

	/** Where the popover opens: next to the text selection, else near the top of this pane. */
	function anchor(range: [number, number] | null): { x: number; y: number } {
		const sel = window.getSelection();
		if (sel && !sel.isCollapsed && sel.rangeCount) {
			const r = sel.getRangeAt(0).getBoundingClientRect();
			if (r.width || r.height) return { x: r.left, y: r.bottom + 6 };
		}
		const p = range && (isMd ? mdView?.pointAtLine(range[0]) : codeView?.pointAtLine(range[0]));
		if (p) return p;
		const r = paneEl?.getBoundingClientRect();
		return { x: (r?.left ?? 0) + 48, y: (r?.top ?? 0) + 96 };
	}

	function mention(range: [number, number] | null, at?: { x: number; y: number }) {
		if (!tab) return;
		mentionDraft.set({ root: tab.root, rel: tab.rel, range, isDir: false, at: at ?? anchor(range) });
	}

	/** The Alt+K action for the current selection; `at` (a right-click point) anchors the popover and picks the block under it. */
	function mentionSelection(at?: { x: number; y: number }, target?: Element) {
		if (!tab) return;
		if (tab.mode === 'table' && tableView) {
			let table: MentionDraft['table'] | null;
			try {
				table = tableView.mentionInfo();
			} catch (err) {
				toast(err instanceof Error ? err.message : String(err));
				return;
			}
			if (table) {
				mentionDraft.set({
					root: tab.root,
					rel: tab.rel,
					range: null,
					isDir: false,
					at: at ?? tableView.pointAtSelection() ?? anchor(null),
					table
				});
				return;
			}
			mention(null, at);
			return;
		}
		const inRender = isMd && tab.mode === 'render';
		let range = mentionRange(inRender, mdView?.selectionLines() ?? null, picked);
		if (!range && inRender && at && target) range = mdView?.blockLinesAt(target, at.y) ?? null;
		mention(range, at);
	}

	function onContentMenu(e: MouseEvent) {
		const t = e.target as Element;
		if (e.defaultPrevented || !tab || t.closest('.vtabs, input, textarea')) return;
		e.preventDefault();
		const at = menuPoint(e);
		const isTable = tab.mode === 'table';
		const text = isTable ? '' : (mdView && isMd ? mdView.selectedText() : (codeView?.selectedText() ?? ''));
		const canCopy = isTable ? !!tableView?.hasSelection() : text !== '';
		const canSelectAll = !isTable && !(isMd && tab.mode === 'render') && !!(isMd ? mdView : codeView) && tab.mode !== 'image' && tab.mode !== 'binary';
		openContextMenu(viewerContentMenu(tab.rel, { canCopy, canSelectAll }), at, (id) => {
			if (id === 'copy') {
				if (isTable) void tableView?.copySelection();
				else void writeText(text).then(() => toast('Disalin'), () => toast('Gagal menyalin'));
			} else if (id === 'selectAll') {
				if (isMd) mdView?.selectAll();
				else codeView?.selectAll();
			} else if (id === 'mention') mentionSelection(at, t);
		});
	}

	function paneKey(e: KeyboardEvent) {
		if (isMentionKey(e, 'viewer') && tab) {
			e.preventDefault();
			mentionSelection();
			return;
		}
		if (e.key === '\\' && (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey) {
			e.preventDefault();
			split();
		}
	}
</script>

<svelte:window onpointerdown={(e) => menu && !menuEl?.contains(e.target as Node) && (menu = null)} onblur={() => (menu = null)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="pane" bind:this={paneEl} class:focused onpointerdown={() => viewer.update((s) => focusGroup(s, gi))} onkeydown={paneKey} oncontextmenu={onContentMenu}>
	<div class="vtabs">
		<div class="tablist" role="tablist" aria-label="File terbuka">
			{#each group.tabs as t, ti (t.root + '\n' + t.rel)}
				{@const on = ti === group.active}
				<div class="vtab" class:on class:focused={on && focused} oncontextmenu={(e) => openMenu(e, ti)} role="presentation">
					<button
						bind:this={tabEls[ti]}
						class="vtab-main"
						role="tab"
						aria-selected={on}
						title={t.rel}
						onpointerdown={(e) => onTabDrag?.(ti, e)}
						onclick={() => viewer.update((s) => activateTab(s, gi, ti))}
					>
						{base(t.rel)}{#if isDirtyKey($edits, t.root, t.rel)}<span class="dirty" aria-label="belum disimpan" title="Belum disimpan">●</span>{/if}
					</button>
					<button
						class="vtab-close icon-btn"
						aria-label="Tutup {t.rel}"
						title="Tutup"
						onclick={() => void closeAt(ti)}
					>
						<HugeiconsIcon icon={Cancel01Icon} size={14} strokeWidth={1.8} />
					</button>
				</div>
			{/each}
		</div>
		<button class="split icon-btn" aria-label="Split penampil" title="Split (Ctrl+\)" onclick={split}>
			<HugeiconsIcon icon={LayoutTwoColumnIcon} size={16} strokeWidth={1.8} />
		</button>
		{#if gi === $viewer.groups.length - 1}
			<button class="split icon-btn" aria-label="Sembunyikan viewer" title="Sembunyikan viewer" onclick={toggleViewer}>
				<HugeiconsIcon icon={SidebarRightIcon} size={16} strokeWidth={1.8} />
			</button>
		{/if}
	</div>
	{#if tab}
		{@const tabIdx = group.tabs.findIndex((x) => x.root === tab.root && x.rel === tab.rel)}
		<div class="path-row">
			<PathHeader title={base(tab.rel)} path={joinPath(tab.root, tab.rel)} />
			{#if canEdit(tab.mode, editInfo.editable)}
				{#if editingTab}
					{#if editInfo.prettier}
						<button class="as-table" title="Format dengan Prettier project (Shift+Alt+F)" onclick={() => void codeView?.format()}>Format</button>
					{/if}
					<button class="as-table" class:primary={dirtyTab} title="Simpan (Ctrl+S)" onclick={() => void codeView?.save()}>Simpan</button>
					<button class="as-table" onclick={() => void stopEditing()}>Selesai</button>
				{:else}
					<button class="as-table" title="Edit file ini" onclick={() => tab && startEdit(editKey(tab.root, tab.rel))}>Edit</button>
				{/if}
			{/if}
			{#if tab.mode === 'code' && isRawable(tab.rel) && !editingTab}
				<button class="as-table" onclick={() => tabIdx >= 0 && viewer.update((s) => setMode(s, gi, tabIdx, 'table'))}>
					Lihat tabel
				</button>
			{/if}
		</div>
		{#key tab.root + '\n' + tab.rel + '\n' + (tab.mode === 'table' ? 't' : '')}
			{@const ti = tabIdx}
			{#if tab.mode === 'table'}
				{#await loadTableView()}
					<p class="loading" role="status">Memuat…</p>
				{:then TableView}
					<TableView
						bind:this={tableView}
						root={tab.root}
						rel={tab.rel}
						scroll={tab.scroll}
						onScroll={(top) => ti >= 0 && viewer.update((s) => setScroll(s, gi, ti, top))}
						onRaw={() => ti >= 0 && viewer.update((s) => setMode(s, gi, ti, 'code'))}
					/>
				{:catch}
					<p class="loading" role="alert">Gagal memuat penampil tabel</p>
				{/await}
			{:else if isMd}
				<MarkdownView
					bind:this={mdView}
					root={tab.root}
					rel={tab.rel}
					{gi}
					mode={tab.mode}
					scroll={tab.scroll}
					sent={tab.sent}
					onMode={(m) => ti >= 0 && viewer.update((s) => setMode(s, gi, ti, m))}
					onScroll={(top) => ti >= 0 && viewer.update((s) => setScroll(s, gi, ti, top))}
					onSelect={(r) => (picked = r)}
					onOpenFile={(r) => viewer.update((s) => openFile(s, tab.root, r, gi as 0 | 1))}
					onMention={(r) => {
						picked = r;
						mention(r);
					}}
				/>
			{:else}
				{@const mdEdit = tab.mode === 'render' || tab.mode === 'source'}
				<CodeView
					bind:this={codeView}
					root={tab.root}
					rel={tab.rel}
					scroll={mdEdit ? 0 : tab.scroll}
					sent={tab.sent}
					onScroll={(top) => !mdEdit && ti >= 0 && viewer.update((s) => setScroll(s, gi, ti, top))}
					onSelect={(r) => (picked = r)}
					onEditInfo={(i) => (editInfo = i)}
				/>
			{/if}
		{/key}
		{#if picked}
			<div class="picked" aria-live="polite">
				{picked[0] === picked[1] ? `Baris ${picked[0]}` : `Baris ${picked[0]}–${picked[1]}`}
			</div>
		{/if}
	{/if}
</div>

{#if menu}
	<div class="menu ui-zoom" bind:this={menuEl} style:left="{toLayout(menu.x, $uiZoom)}px" style:top="{toLayout(menu.y, $uiZoom)}px" role="menu" tabindex="-1" onkeydown={menuKey}>
		{#each items as it (it.label)}
			<button role="menuitem" onclick={() => run(it.act)}>{it.label}</button>
		{/each}
	</div>
{/if}

<style>
	.pane {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		min-height: 0;
	}
	.vtabs {
		display: flex;
		align-items: stretch;
		background: var(--chrome);
		border-bottom: 1px solid var(--line);
		flex-shrink: 0;
	}
	.tablist {
		display: flex;
		flex: 1;
		min-width: 0;
		overflow-x: auto;
		scrollbar-width: none;
	}
	.vtab {
		display: flex;
		align-items: center;
		flex-shrink: 0;
		color: var(--dim);
		border-top: 2px solid transparent;
	}
	.vtab.on {
		background: var(--bg);
		color: var(--text);
	}
	.vtab.focused {
		border-top-color: var(--working);
	}
	.vtab-main,
	.vtab-close,
	.split {
		height: 30px;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
		white-space: nowrap;
	}
	.vtab-main {
		padding: 0 4px 0 10px;
	}
	.vtab-close {
		display: grid;
		place-items: center;
		width: 24px;
		margin-right: 4px;
	}
	.split {
		display: grid;
		place-items: center;
		width: 30px;
		flex-shrink: 0;
		color: var(--dim);
	}
	.vtab-close:hover,
	.vtab-main:hover,
	.split:hover {
		color: var(--text);
	}
	.path-row {
		display: flex;
		align-items: center;
		min-width: 0;
		flex-shrink: 0;
	}
	.path-row > :global(:first-child) {
		flex: 1;
		min-width: 0;
	}
	.dirty {
		margin-left: 5px;
		color: var(--warn);
		font-size: 9px;
		vertical-align: 1px;
	}
	.as-table.primary {
		border-color: var(--working);
		color: var(--text);
	}
	.as-table {
		flex-shrink: 0;
		height: 22px;
		margin-right: 8px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 5px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.as-table:hover,
	.as-table:focus-visible {
		color: var(--text);
		background: var(--tab-active);
	}
	.loading {
		margin: 0;
		padding: 12px;
		color: var(--dim);
		font-size: 12px;
	}
	.picked {
		padding: 3px 12px;
		border-top: 1px solid var(--line);
		background: var(--chrome);
		color: var(--dim);
		font-size: 11px;
		flex-shrink: 0;
	}
	.menu {
		position: fixed;
		z-index: 50;
		display: flex;
		flex-direction: column;
		min-width: 200px;
		padding: 4px;
		background: var(--chrome);
		border: 1px solid var(--line);
		border-radius: 8px;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
	}
	.menu button {
		padding: 6px 10px;
		border: 0;
		border-radius: 5px;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.menu button:hover,
	.menu button:focus-visible {
		background: var(--tab-active);
	}
</style>
