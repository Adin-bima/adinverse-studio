export type PanelId = 'sidebar' | 'terminal' | 'viewer' | 'tree';

export function panelOrder(mirrored: boolean): PanelId[] {
	return mirrored ? ['tree', 'viewer', 'terminal', 'sidebar'] : ['sidebar', 'terminal', 'viewer', 'tree'];
}

export function sidebarEdge(mirrored: boolean): 'left' | 'right' {
	return mirrored ? 'right' : 'left';
}

/**
 * CSS `order` of a panel. The DOM keeps one fixed sequence and only this value
 * changes, so mirroring never remounts the terminal (no xterm rebuild, no PTY restart).
 */
export function panelSlot(mirrored: boolean, id: PanelId): number {
	return panelOrder(mirrored).indexOf(id);
}

/** Width change for a pointer or key delta `dx`; a right-edge sidebar grows when dragged left. */
export function resizeDelta(edge: 'left' | 'right', dx: number): number {
	return (edge === 'right' ? -1 : 1) * dx;
}

/** The terminal shrinks to a strip only while a viewer tab is open. */
export function terminalMinimized(pref: boolean, viewerTabs: number): boolean {
	return pref && viewerTabs > 0;
}

/** Closing the last viewer tab restores the terminal; otherwise the preference stays. */
export function nextTerminalPref(pref: boolean, _prevTabs: number, tabs: number): boolean {
	return tabs === 0 ? false : pref;
}

/** Fit and PTY resize run only for a shown, unminimized host with a real size. */
export function canFit(o: { visible: boolean; minimized: boolean; w: number; h: number }): boolean {
	return o.visible && !o.minimized && o.w > 0 && o.h > 0;
}

/** A PTY attach needs a measured size and an unminimized host. */
export function canAttach(o: { minimized: boolean; sized: boolean }): boolean {
	return !o.minimized && o.sized;
}
