import type { PtySize } from './api';
import type { Rect, SessionView } from './types';

/** Last herdr protocol (herdr 0.8) whose layout rects are PTY cells. */
export const LAST_PTY_COORDS_PROTOCOL = 19;

function shift(r: Rect, dx: number, dy: number): Rect {
	return { ...r, x: r.x + dx, y: r.y + dy };
}

/**
 * Puts the focused tab's layout in PTY cells, as the crop and hit-tests expect.
 *
 * herdr 0.8 reports the pane area at its place in the client grid (after the
 * sidebar and tab bar). herdr 0.9 reports it at 0,0 with the right size, so
 * nothing would be cropped and the TUI sidebar would stay visible. In herdr
 * 0.9 the sidebar is on the left and the tab bar on top, so the cells the
 * area is missing go before it. Rects that already have an offset, fill the
 * PTY, or do not fit it (laid out for another client) are kept as they are.
 */
export function toPtyCoords(view: SessionView, pty: PtySize | null): SessionView {
	const area = view.layoutArea;
	if (view.protocol <= LAST_PTY_COORDS_PROTOCOL || !pty || !area || !view.layout) return view;
	if (area.x !== 0 || area.y !== 0) return view;
	const dx = pty.cols - area.width;
	const dy = pty.rows - area.height;
	if (dx < 0 || dy < 0 || (dx === 0 && dy === 0)) return view;
	const l = view.layout;
	const moved = shift(area, dx, dy);
	return {
		...view,
		layoutArea: moved,
		layout: {
			...l,
			area: shift(l.area, dx, dy),
			panes: l.panes.map((p) => ({ ...p, rect: shift(p.rect, dx, dy) })),
			splits: l.splits.map((s) => ({ ...s, rect: shift(s.rect, dx, dy) }))
		}
	};
}
