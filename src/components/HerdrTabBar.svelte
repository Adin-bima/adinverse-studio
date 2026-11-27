<script lang="ts">
	import { tick } from 'svelte';
	import { copyAgentRef, copyId } from '../lib/agent-ref';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ComputerTerminal01Icon, LayoutTwoColumnIcon, PlusSignIcon, SidebarRightIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { askConfirm, menuPoint, openMenu } from '../lib/menu-store';
	import { saveTabLayout } from '../lib/layout-save';
	import { closeTabNeedsConfirm, herdrTabMenu } from '../lib/menus';
	import { renameParams } from '../lib/rename';
	import { hasUnseen, unseenText } from '../lib/seen';
	import { statusMarker, tabStatus } from '../lib/sidebar';
	import { prefs, seenMap, terminalMin, toggleTerminal, toggleViewer, viewerHidden, viewerTabCount } from '../lib/stores';
	import type { SessionView, Tab } from '../lib/types';
	import InlineRename from './InlineRename.svelte';
	import type SaveLayoutDialogType from './SaveLayoutDialog.svelte';
	import { loadSaveLayoutDialog } from '../lib/lazy';
	import { toast } from '../lib/toast';

	let { session, view, canHideTerminal = false }: { session: string; view: SessionView; canHideTerminal?: boolean } = $props();

	let error = $state('');
	let renamingId = $state<string | null>(null);
	let savingTabId = $state<string | null>(null);
	// Loaded on first use; most sessions never save a layout.
	let SaveLayoutDialog = $state<typeof SaveLayoutDialogType | null>(null);

	function startSave(tabId: string) {
		loadSaveLayoutDialog().then(
			(c) => {
				SaveLayoutDialog = c;
				savingTabId = tabId;
			},
			(e) => toast(api.errorText(e))
		);
	}
	const tabEls: Record<string, HTMLButtonElement> = {};

	/** herdr reports a reset tab label as its number; show it once. */
	const shownLabel = (t: Tab) => (t.label && t.label !== String(t.number) ? t.label : null);
	const tabName = (t: Tab) => shownLabel(t) ?? `Tab ${t.number}`;

	async function endRename(id: string) {
		renamingId = null;
		await tick();
		if (document.activeElement === document.body) tabEls[id]?.focus();
	}

	async function commitRename(t: Tab, value: string) {
		const params = renameParams('tab', t.id, value, { tabNumber: t.number });
		if (params.label === '' || params.label === (t.label ?? String(t.number))) {
			await endRename(t.id);
			return;
		}
		await api.herdrCall(session, 'tab.rename', params);
		await endRename(t.id);
	}

	async function closeHerdrTab(t: Tab) {
		const need = closeTabNeedsConfirm(view, t.id);
		if (need) {
			const ok = await askConfirm({
				title: `Tutup tab ${tabName(t)}?`,
				body: `${need.working} agent masih bekerja. Agent di tab ini akan berhenti.`,
				confirmLabel: 'Tutup tab',
				danger: true
			});
			if (!ok) return;
		}
		await call('tab.close', { tab_id: t.id });
	}

	function onContextMenu(e: MouseEvent, t: Tab) {
		e.preventDefault();
		openMenu(herdrTabMenu(t), menuPoint(e), (id) => {
			if (id === 'copyTabId') void copyId(t.id);
			else if (id === 'agentRef:read' || id === 'agentRef:send') {
				void copyAgentRef(
					{ kind: 'tab', session, view, workspaceId: t.workspaceId, tabId: t.id },
					id === 'agentRef:read' ? 'read' : 'send'
				);
			} else
			if (id === 'rename') renamingId = t.id;
			else if (id === 'newTab') call('tab.create', { workspace_id: t.workspaceId, focus: true });
			else if (id === 'saveLayout') startSave(t.id);
			else if (id === 'close') closeHerdrTab(t);
		});
	}

	const wsId = $derived(view.focusedWorkspaceId);
	const tabs = $derived(
		wsId ? view.tabs.filter((t) => t.workspaceId === wsId).sort((a, b) => a.number - b.number) : []
	);

	async function call(method: string, params: Record<string, unknown>) {
		error = '';
		try {
			await api.herdrCall(session, method, params);
		} catch (e) {
			error = api.errorText(e);
		}
	}
</script>

{#if savingTabId && SaveLayoutDialog}
	{@const tabId = savingTabId}
	<SaveLayoutDialog
		existing={$prefs.layouts.map((l) => l.name)}
		onSave={(name) => {
			savingTabId = null;
			saveTabLayout(session, tabId, name);
		}}
		onCancel={() => (savingTabId = null)}
	/>
{/if}

{#if wsId}
	<nav class="bar ui-zoom" aria-label="Tab space">
		{#if canHideTerminal}
			<button
				class="edge icon-btn"
				aria-label={$terminalMin ? 'Tampilkan terminal' : 'Sembunyikan terminal'}
				title={$terminalMin ? 'Tampilkan terminal' : 'Sembunyikan terminal'}
				onclick={toggleTerminal}
			>
				<HugeiconsIcon icon={ComputerTerminal01Icon} size={16} strokeWidth={1.8} />
			</button>
		{/if}
		{#if $viewerHidden}
			<button
				class="edge show-viewer"
				aria-label="Tampilkan viewer ({$viewerTabCount} file)"
				title="Tampilkan viewer ({$viewerTabCount} file)"
				onclick={toggleViewer}
			>
				<HugeiconsIcon icon={SidebarRightIcon} size={16} strokeWidth={1.8} />
				{$viewerTabCount}
			</button>
		{/if}
		<ul class="tabs">
			{#each tabs as t (t.id)}
				{@const marker = statusMarker(tabStatus(view.panes, t.id))}
				{@const unseen = hasUnseen(
					session,
					view.panes.filter((p) => p.tabId === t.id),
					$seenMap
				)}
				{@const markerText = unseenText(marker.text, unseen)}
				{@const isActive = t.id === view.focusedTabId}
				{@const label = shownLabel(t)}
				<li>
					{#if renamingId === t.id}
						<div class="tab active editing">
							<span class="marker {marker.kind}" class:unseen aria-hidden="true"></span>
							<span class="label">{t.number}</span>
							<InlineRename
								value={label ?? ''}
								label="Nama tab {t.number}"
								onCommit={(v) => commitRename(t, v)}
								onCancel={() => endRename(t.id)}
							/>
						</div>
					{:else}
						<button
							bind:this={tabEls[t.id]}
							class="tab"
							class:active={isActive}
							class:blocked={marker.kind === 'blocked'}
							aria-current={isActive ? 'true' : undefined}
							title={markerText}
							onclick={() => call('tab.focus', { tab_id: t.id })}
							ondblclick={() => (renamingId = t.id)}
							oncontextmenu={(e) => onContextMenu(e, t)}
						>
							<span class="marker {marker.kind}" class:unseen aria-hidden="true"></span>
							<span class="label">{t.number}{label ? ` · ${label}` : ''}</span>
							{#if t.paneCount > 1}
								<span class="panes" title="{t.paneCount} pane">
									{t.paneCount}<HugeiconsIcon icon={LayoutTwoColumnIcon} size={12} strokeWidth={1.8} />
								</span>
								<span class="sr-only">, {t.paneCount} pane</span>
							{/if}
							<span class="sr-only">, {markerText}</span>
						</button>
					{/if}
				</li>
			{/each}
		</ul>
		<button class="new" onclick={() => call('tab.create', { workspace_id: wsId, focus: true })}>
			<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
			Tab
		</button>
		{#if error}<span class="error" role="alert" title={error}>{error}</span>{/if}
	</nav>
{/if}

<style>
	.bar {
		display: flex;
		align-items: center;
		gap: 4px;
		min-height: 34px;
		padding: 0 8px;
		background: var(--chrome);
		border-bottom: 1px solid var(--line);
		overflow-x: auto;
		scrollbar-width: none;
		flex-shrink: 0;
	}
	.tabs {
		display: flex;
		gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.tab {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 26px;
		padding: 0 10px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.tab:hover {
		color: var(--text);
		background: var(--line);
	}
	.tab.active {
		background: var(--tab-active);
		color: var(--text);
	}
	.tab:focus-visible,
	.new:focus-visible {
		outline-offset: -2px;
	}
	.tab.editing {
		cursor: default;
	}
	.tab.editing :global(.field) {
		width: 140px;
	}
	.panes {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		line-height: 1;
	}
	.new {
		display: flex;
		align-items: center;
		gap: 4px;
		height: 26px;
		padding: 0 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		white-space: nowrap;
		cursor: pointer;
	}
	.new:hover {
		color: var(--text);
		background: var(--line);
	}
	.edge {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 4px;
		height: 26px;
		min-width: 26px;
		flex-shrink: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.edge:hover {
		color: var(--text);
		background: var(--line);
	}
	.edge:focus-visible {
		outline-offset: -2px;
	}
	.tab.blocked .label {
		font-weight: 600;
	}
	.error {
		flex: 1;
		min-width: 120px;
		padding: 2px 0;
		color: var(--warn);
		font-size: 12px;
		line-height: 1.3;
		overflow-wrap: anywhere;
	}
</style>
