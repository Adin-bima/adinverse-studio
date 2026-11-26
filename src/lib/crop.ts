import type { Rect } from './types';

export type Crop = {
	left: number;
	top: number;
	right: number;
	bottom: number;
	ptyCols: number;
	ptyRows: number;
};

/**
 * Hides the TUI chrome (herdr sidebar, tab bar, status line) around the pane
 * area. `area` is in cells of the current PTY (`ptyCols` x `ptyRows`). The
 * result is the PTY size that leaves exactly `visibleCols` x `visibleRows`
 * cells for the pane area, plus the cells to clip on each side. Without an
 * area yet, nothing is cropped.
 */
export function cropFor(
	area: Rect | null,
	ptyCols: number,
	ptyRows: number,
	visibleCols: number,
	visibleRows: number
): Crop {
	if (!area) {
		return { left: 0, top: 0, right: 0, bottom: 0, ptyCols: visibleCols, ptyRows: visibleRows };
	}
	const left = Math.max(0, area.x);
	const top = Math.max(0, area.y);
	const right = Math.max(0, ptyCols - (area.x + area.width));
	const bottom = Math.max(0, ptyRows - (area.y + area.height));
	return {
		left,
		top,
		right,
		bottom,
		ptyCols: visibleCols + left + right,
		ptyRows: visibleRows + top + bottom
	};
}

export type Size = { cols: number; rows: number };
export type Insets = { left: number; top: number; right: number; bottom: number };

/** Chrome around `area` in a `cols` x `rows` grid; null if the area does not fit it. */
export function insetsOf(area: Rect, cols: number, rows: number): Insets | null {
	const ins = {
		left: area.x,
		top: area.y,
		right: cols - area.x - area.width,
		bottom: rows - area.y - area.height
	};
	return Object.values(ins).some((v) => v < 0) ? null : ins;
}

/** PTY size and offsets that leave `visibleCols` x `visibleRows` for the pane area. */
export function cropFromInsets(ins: Insets | null, visibleCols: number, visibleRows: number): Crop {
	const i = ins ?? { left: 0, top: 0, right: 0, bottom: 0 };
	return {
		...i,
		ptyCols: visibleCols + i.left + i.right,
		ptyRows: visibleRows + i.top + i.bottom
	};
}

/** A view counts only this long after the last size sent to the PTY. */
export const SETTLE_MS = 300;

/**
 * Largest chrome herdr plausibly draws: sidebar on the left, tab bar and
 * status line. Larger insets come from an area laid out for another
 * client's (smaller) grid.
 */
export const MAX_INSETS: Insets = { left: 80, top: 3, right: 3, bottom: 3 };
/** How long learning stays frozen after repeated growth at one visible size. */
export const FREEZE_MS = 5000;

function sameSize(a: Size | null, b: Size | null): boolean {
	return !!a && !!b && a.cols === b.cols && a.rows === b.rows;
}

/**
 * Learns herdr's chrome insets from settled views only.
 *
 * A view carries the PTY size applied when it was emitted, but herdr may
 * still report the area laid out for an earlier size, or for another
 * client's size. Such a pair gives wrong chrome, and resizing from it can
 * loop or leave the pane's last rows below the visible window. A pair is
 * settled when its PTY size is the last size sent and nothing was sent for
 * SETTLE_MS. The insets are re-learned when a settled view disagrees (the
 * chrome changed: TUI sidebar toggled, tab bar appeared).
 */
export class ChromeLearner {
	insets: Insets | null = null;
	// Visible size at the last accepted learn, and how many learns in a row
	// grew the PTY at that same size.
	private learnedAt: Size | null = null;
	private growStreak = 0;
	private frozenUntil = 0;
	private frozenAt: Size | null = null;

	/**
	 * Returns 'changed' when the insets were (re)learned, 'same' when the view
	 * is settled and agrees or cannot be used, or the ms to wait until it would
	 * be settled. `visible` is the visible cell count the crop is applied to.
	 *
	 * Guards against another client owning herdr's layout with a smaller grid
	 * (its area still looks settled here): insets over MAX_INSETS are
	 * rejected, and a second learn in a row that grows the PTY at an unchanged
	 * visible size freezes learning until the visible size changes or
	 * FREEZE_MS pass.
	 */
	observe(
		area: Rect | null,
		ptySize: Size | null,
		sent: Size | null,
		sentAt: number,
		now: number,
		visible: Size | null = null
	): 'changed' | 'same' | number {
		if (!area || !ptySize || !sent) return 'same';
		if (ptySize.cols !== sent.cols || ptySize.rows !== sent.rows) return 'same';
		const wait = sentAt + SETTLE_MS - now;
		if (wait > 0) return wait;
		const ins = insetsOf(area, ptySize.cols, ptySize.rows);
		if (!ins) return 'same';
		if (
			ins.left > MAX_INSETS.left ||
			ins.top > MAX_INSETS.top ||
			ins.right > MAX_INSETS.right ||
			ins.bottom > MAX_INSETS.bottom
		) {
			return 'same';
		}
		if (this.frozenUntil) {
			if (now < this.frozenUntil && sameSize(visible, this.frozenAt)) return 'same';
			this.frozenUntil = 0;
			this.frozenAt = null;
			this.growStreak = 0;
		}
		const cur = this.insets;
		if (
			cur &&
			cur.left === ins.left &&
			cur.top === ins.top &&
			cur.right === ins.right &&
			cur.bottom === ins.bottom
		) {
			return 'same';
		}
		const grows =
			!!cur &&
			(ins.left + ins.right > cur.left + cur.right || ins.top + ins.bottom > cur.top + cur.bottom);
		if (grows && sameSize(visible, this.learnedAt)) {
			this.growStreak += 1;
			if (this.growStreak >= 2) {
				this.frozenUntil = now + FREEZE_MS;
				this.frozenAt = visible;
				return 'same';
			}
		} else {
			this.growStreak = 0;
		}
		this.insets = ins;
		this.learnedAt = visible;
		return 'changed';
	}
}
