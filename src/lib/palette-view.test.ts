import { expect, test, vi } from 'vitest';
import { refPaletteItems } from './agent-ref';
import { mcpPaletteCommands } from './mcp-install';
import { buildItems, type PaletteHandlers } from './palette';
import { explorerItems } from './palette-explorer';
import { viewPaletteCommands } from './palette-view';
import { queueCommands } from './queue';
import { reminderPaletteCommands } from './reminders';
import { settingsCommands } from './settings';
import { EMPTY_VIEWER, type ViewerState } from './viewer-state';

const noop = () => {};
const view = (viewerOpen: boolean, minimized = false) =>
	viewPaletteCommands({ viewerOpen, minimized }, { toggleTerminal: noop, zoom: noop, openInbox: noop });

test('viewer-only entries need an open viewer tab', () => {
	expect(view(false).map((i) => i.id)).toEqual([
		'action:zoomIn',
		'action:zoomOut',
		'action:zoomReset',
		'action:openInbox'
	]);
	const open = view(true, true);
	expect(open.map((i) => i.id)).toContain('action:viewerZoomReset');
	expect(open.find((i) => i.id === 'action:toggleTerminal')?.title).toBe('Tampilkan terminal');
});

test('zoom entries route to the right scope', () => {
	const zoom = vi.fn();
	const items = viewPaletteCommands({ viewerOpen: true, minimized: false }, { toggleTerminal: noop, zoom, openInbox: noop });
	items.find((i) => i.id === 'action:viewerZoomOut')!.run();
	items.find((i) => i.id === 'action:zoomIn')!.run();
	expect(zoom.mock.calls).toEqual([
		['viewer', 'out'],
		['ui', 'in']
	]);
});

test('the whole palette has every command once (no duplicate ids or titles)', () => {
	const handlers = new Proxy({}, { get: () => noop }) as PaletteHandlers;
	const viewer: ViewerState = {
		...EMPTY_VIEWER,
		groups: [{ tabs: [{ root: '/r', rel: 'a.md', mode: 'render', scroll: 0, sent: [] }], active: 0 }]
	};
	const extra = [
		...explorerItems({ hasSpace: true, explorerShown: true, viewer }, { fileSearch: noop, toggleExplorer: noop, updateViewer: noop }),
		...settingsCommands(noop),
		...refPaletteItems(null, null),
		...reminderPaletteCommands({ create: noop }),
		...mcpPaletteCommands(noop),
		...view(true),
		...queueCommands(false, { openPanel: noop, openForm: noop, setPaused: noop })
	];
	const items = buildItems({ views: [], active: null, layouts: [], handlers, extra });
	const ids = items.map((i) => i.id);
	expect(ids.length).toBe(new Set(ids).size);
	const titles = items.map((i) => i.title);
	expect(titles.length).toBe(new Set(titles).size);
	for (const id of ['settings.open', 'mcp.install', 'zoomIn', 'viewerZoomIn', 'openInbox', 'toggleTerminal', 'copyPaneId', 'agentRef.send']) {
		expect(ids.filter((x) => x === `action:${id}`), id).toHaveLength(1);
	}
});

test('terminal and viewer hide entries follow the state', () => {
	const mk = (minimized: boolean, viewerHidden: boolean) =>
		viewPaletteCommands({ viewerOpen: true, minimized, viewerHidden }, { toggleTerminal: noop, toggleViewer: noop, zoom: noop, openInbox: noop });
	const a = mk(false, false);
	expect(a.find((i) => i.id === 'action:toggleTerminal')?.title).toBe('Sembunyikan terminal');
	expect(a.find((i) => i.id === 'action:toggleViewer')?.title).toBe('Sembunyikan viewer');
	expect(mk(false, true).find((i) => i.id === 'action:toggleViewer')?.title).toBe('Tampilkan viewer');
});
