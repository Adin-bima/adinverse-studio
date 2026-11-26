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
