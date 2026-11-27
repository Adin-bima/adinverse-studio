/** First index whose bottom is below `y`, or `n`; bottoms must not decrease. */
export function firstEndingBelow(n: number, bottom: (i: number) => number, y: number): number {
	let lo = 0;
	let hi = n;
	while (lo < hi) {
		const mid = (lo + hi) >> 1;
		if (bottom(mid) > y) hi = mid;
		else lo = mid + 1;
	}
	return lo;
}

/** Index of the block whose box holds `y`, or -1 (between blocks, past the end). */
export function blockAt(n: number, rect: (i: number) => { top: number; bottom: number }, y: number): number {
	const i = firstEndingBelow(n, (k) => rect(k).bottom, y);
	return i < n && rect(i).top <= y ? i : -1;
}

/** Last index whose value is at most `x`, or -1; values must not decrease. */
export function lastAtMost(n: number, value: (i: number) => number, x: number): number {
	let lo = 0;
	let hi = n;
	while (lo < hi) {
		const mid = (lo + hi) >> 1;
		if (value(mid) <= x) lo = mid + 1;
		else hi = mid;
	}
	return lo - 1;
}

/** Size of the hover mention button (px). */
export const MENTION_SIZE = 24;

/**
 * Offset from a block's border-box top that centres a `size` button on the block's first line:
 * padding and border first, then half the leftover of the line box. `lineHeight` is the
 * computed value ("normal" counts as 1.2 x font size). Computed CSS px and client rects share
 * units, so this holds at any viewer zoom.
 */
export function firstLineOffset(
	s: { paddingTop: string; borderTopWidth: string; lineHeight: string; fontSize: string },
	size = MENTION_SIZE
): number {
	const px = (v: string) => Number.parseFloat(v) || 0;
	const lh = s.lineHeight === 'normal' ? px(s.fontSize) * 1.2 : px(s.lineHeight);
	return px(s.paddingTop) + px(s.borderTopWidth) + (lh - size) / 2;
}

/**
 * Height for `contain-intrinsic-size` from a block's border-box `rectHeight`: the size applies
 * to the content box, so vertical padding and border come off. Never negative.
 */
export function contentHeight(
	rectHeight: number,
	s: { paddingTop: string; paddingBottom: string; borderTopWidth: string; borderBottomWidth: string }
): number {
	const px = (v: string) => Number.parseFloat(v) || 0;
	return Math.max(0, rectHeight - px(s.paddingTop) - px(s.paddingBottom) - px(s.borderTopWidth) - px(s.borderBottomWidth));
}
