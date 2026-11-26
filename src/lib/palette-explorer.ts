import { actionItem, type PaletteItem } from './palette';
import { openOtherSide, toggleSplit, type ViewerState } from './viewer-state';

export type ExplorerPaletteHandlers = {
	fileSearch: () => void;
	toggleExplorer: () => void;
	/** Applies a change to the viewer layout (and saves it). */
	updateViewer: (f: (s: ViewerState) => ViewerState) => void;
};

/**
 * Explorer and viewer entries for the command palette (`PaletteCtx.extra`). File search
 * needs a space folder; the split entry needs an open file: with one viewer group it opens
 * the active file on the other side, with two it switches the split direction.
 */
export function explorerItems(
	s: { hasSpace: boolean; explorerShown: boolean; viewer: ViewerState },
	h: ExplorerPaletteHandlers
): PaletteItem[] {
	const out: PaletteItem[] = [];
	const action = (id: string, title: string, run: () => void): void => {
		out.push(actionItem(id, title, run));
	};
	if (s.hasSpace) action('fileSearch', 'Buka file…', h.fileSearch);
	action('explorer', s.explorerShown ? 'Sembunyikan explorer' : 'Tampilkan explorer', h.toggleExplorer);
	const v = s.viewer;
	if (v.groups.length >= 2) {
		action('viewerSplit', v.split === 'row' ? 'Pisah viewer atas/bawah' : 'Pisah viewer kiri/kanan', () =>
			h.updateViewer(toggleSplit)
		);
	} else if (v.groups.length === 1 && v.groups[0].tabs.length > 0) {
		const g = v.groups[0];
		action('viewerSplit', 'Pisah viewer', () => h.updateViewer((x) => openOtherSide(x, 0, g.active)));
	}
	return out;
}
