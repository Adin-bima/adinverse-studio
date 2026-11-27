<script lang="ts">
	import { readText as readClipboard, writeText } from '@tauri-apps/plugin-clipboard-manager';
	import * as api from '../lib/api';
	import { layoutEntries, removeLayout } from '../lib/layout-actions';
	import { loadSaveLayoutDialog } from '../lib/lazy';
	import { saveTabLayout } from '../lib/layout-save';
	import { isLayoutNode, PRESETS, type LayoutNode } from '../lib/layouts';
	import { askConfirm, openMenu } from '../lib/menu-store';
	import { copyAgentRef, copyId } from '../lib/agent-ref';
	import { paneMenu } from '../lib/menus';
	import { prefs, updatePrefs } from '../lib/stores';
	import { moveDestination, paneRenameChange, readText } from '../lib/pane-actions';
	import { applyLayout, closePane, paneCall, splitPane, zoomPane } from '../lib/pane-commands';
	import { toast } from '../lib/toast';
	import type { Pane, SessionView } from '../lib/types';
	import PaneRenamePopover from './PaneRenamePopover.svelte';
	import type SaveLayoutDialogType from './SaveLayoutDialog.svelte';

	type Box = { left: number; top: number; width: number; height: number };

	let {
		session,
		view,
		place,
		bounds,
		paste,
		onDone
	}: {
		session: string;
		view: SessionView | null;
		/** Where a pane is on screen, in px relative to the terminal host. */
		place: (paneId: string) => Box | null;
		bounds: { w: number; h: number };
		/** Sends clipboard text to the PTY the way a terminal paste does. */
		paste: (text: string) => void;
		/** The rename popover closed; the terminal can take the keyboard back. */
		onDone: () => void;
	} = $props();

	let renaming = $state<{ pane: Pane; at: Box } | null>(null);
	let savingTab = $state<string | null>(null);
	// Loaded on first use; most sessions never save a layout.
	let SaveLayoutDialog = $state<typeof SaveLayoutDialogType | null>(null);

	function startSave(tabId: string) {
		if (SaveLayoutDialog) {
			savingTab = tabId;
			return;
		}
		loadSaveLayoutDialog().then(
			(c) => {
				SaveLayoutDialog = c;
				savingTab = tabId;
			},
			(e) => {
				toast(api.errorText(e));
				onDone();
			}
		);
	}

	const call = (method: string, params: Record<string, unknown>) => paneCall(session, method, params);

	/** Asks herdr to focus `paneId` and opens its menu at a viewport point right away. */
	export function open(paneId: string, at: { x: number; y: number }): void {
		const pane = view?.panes.find((p) => p.id === paneId);
		if (!view || !pane) return;
		// Sent before any action the menu can trigger, so herdr handles it first.
		if (view.focusedPaneId !== paneId) call('pane.focus', { pane_id: paneId });
		const tabPanes = view.panes.filter((p) => p.tabId === pane.tabId);
		const model = paneMenu(pane, {
			tabs: view.tabs,
			workspaces: view.workspaces,
			layouts: layoutEntries(tabPanes.length, $prefs.layouts)
		});
		openMenu(model, at, (id) => pick(pane, id));
	}

	function pick(pane: Pane, id: string) {
		const dest = moveDestination(id, pane);
		if (dest) {
			call('pane.move', { pane_id: pane.id, destination: dest });
			return;
		}
		if (id.startsWith('layout:preset:')) {
			const preset = PRESETS.find((p) => p.id === id.slice('layout:preset:'.length));
			if (preset) applyTree(pane, preset.build());
			return;
		}
		if (id.startsWith('layout:saved:')) {
			const saved = $prefs.layouts.find((l) => l.name === id.slice('layout:saved:'.length));
			if (saved && isLayoutNode(saved.root)) applyTree(pane, saved.root);
			return;
		}
		if (id.startsWith('layout:delete:')) {
			deleteLayout(id.slice('layout:delete:'.length));
			return;
		}
		if (id === 'agentRef:read' || id === 'agentRef:send') {
			if (view) {
				void copyAgentRef(
					{ kind: 'pane', session, view, workspaceId: pane.workspaceId, tabId: pane.tabId, paneId: pane.id },
					id === 'agentRef:read' ? 'read' : 'send'
				);
			}
			return;
		}
		switch (id) {
			case 'copyPaneId':
				void copyId(pane.id);
				break;
			case 'copySpaceId':
				void copyId(pane.workspaceId);
				break;
			case 'saveLayout':
				startSave(pane.tabId);
				break;
			case 'splitRight':
			case 'splitDown':
				splitPane(session, pane, id === 'splitRight' ? 'right' : 'down');
				break;
			case 'zoom':
				zoomPane(session, pane);
				break;
			case 'rename': {
				const at = place(pane.id);
				if (at) renaming = { pane, at };
				break;
			}
			case 'copyScreen':
				copyScreen(pane);
				break;
			case 'paste':
				pasteClipboard();
				break;
			case 'close':
				closePane(session, pane);
				break;
		}
	}

	async function deleteLayout(name: string) {
		const ok = await askConfirm({
			title: `Hapus layout ${name}?`,
			body: 'Layout tersimpan ini akan dihapus.',
			confirmLabel: 'Hapus layout',
			danger: true
		});
		if (ok) updatePrefs({ layouts: removeLayout($prefs.layouts, name) });
	}

	const applyTree = (pane: Pane, tree: LayoutNode) => applyLayout(session, pane, tree);

	async function copyScreen(pane: Pane) {
		const r = await call('pane.read', { pane_id: pane.id, source: 'visible', format: 'text' });
		if (r === undefined) return;
		try {
			await writeText(readText(r));
			toast('Isi layar disalin');
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	async function pasteClipboard() {
		try {
			const text = await readClipboard();
			if (text) paste(text);
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	function endRename() {
		renaming = null;
		onDone();
	}

	async function commitRename(pane: Pane, value: string) {
		const params = paneRenameChange(pane, value);
		if (params) {
			// A rejection reaches InlineRename, which shows it and cancels.
			await api.herdrCall(session, 'pane.rename', params);
		}
		endRename();
	}

	// The pane went away while renaming: drop the popover.
	$effect(() => {
		if (renaming && !view?.panes.some((p) => p.id === renaming?.pane.id)) renaming = null;
	});
</script>

{#if savingTab && SaveLayoutDialog}
	{@const tabId = savingTab}
	<SaveLayoutDialog
		existing={$prefs.layouts.map((l) => l.name)}
		onSave={(name) => {
			savingTab = null;
			saveTabLayout(session, tabId, name);
			onDone();
		}}
		onCancel={() => {
			savingTab = null;
			onDone();
		}}
	/>
{/if}

{#if renaming}
	{@const r = renaming}
	<PaneRenamePopover
		value={r.pane.label ?? ''}
		placeholder={r.pane.title ?? r.pane.agent ?? undefined}
		at={r.at}
		{bounds}
		onCommit={(v) => commitRename(r.pane, v)}
		onCancel={endRename}
	/>
{/if}
