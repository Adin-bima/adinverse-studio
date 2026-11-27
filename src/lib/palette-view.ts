import { actionItem, type PaletteItem } from './palette';
import type { ZoomOp, ZoomScope } from './zoom';

/**
 * Terminal, zoom and notification entries for the command palette (`PaletteCtx.extra`).
 * Terminal minimize and viewer zoom need an open viewer tab.
 */
export function viewPaletteCommands(
	s: { viewerOpen: boolean; minimized: boolean; viewerHidden?: boolean },
	h: { toggleTerminal: () => void; toggleViewer?: () => void; zoom: (scope: ZoomScope, op: ZoomOp) => void; openInbox: () => void }
): PaletteItem[] {
	const out: PaletteItem[] = [];
	if (s.viewerOpen) {
		out.push(actionItem('toggleTerminal', s.minimized ? 'Tampilkan terminal' : 'Sembunyikan terminal', h.toggleTerminal));
		if (h.toggleViewer) {
			out.push(actionItem('toggleViewer', s.viewerHidden ? 'Tampilkan viewer' : 'Sembunyikan viewer', h.toggleViewer));
		}
	}
	out.push(
		actionItem('zoomIn', 'Perbesar', () => h.zoom('ui', 'in')),
		actionItem('zoomOut', 'Perkecil', () => h.zoom('ui', 'out')),
		actionItem('zoomReset', 'Reset zoom', () => h.zoom('ui', 'reset'))
	);
	if (s.viewerOpen) {
		out.push(
			actionItem('viewerZoomIn', 'Perbesar viewer', () => h.zoom('viewer', 'in')),
			actionItem('viewerZoomOut', 'Perkecil viewer', () => h.zoom('viewer', 'out')),
			actionItem('viewerZoomReset', 'Reset zoom viewer', () => h.zoom('viewer', 'reset'))
		);
	}
	out.push(actionItem('openInbox', 'Buka notifikasi', h.openInbox));
	return out;
}
