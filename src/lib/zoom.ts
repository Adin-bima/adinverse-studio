import { get, writable } from 'svelte/store';
import { updatePrefs } from './stores';

export const ZOOM_STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2] as const;
export const ZOOM_MIN = 0.5;
export const ZOOM_MAX = 2;

export type ZoomOp = 'in' | 'out' | 'reset';
export type ZoomScope = 'ui' | 'viewer';

/** Debounce before a terminal re-fits after a global zoom change. */
export const ZOOM_REFIT_MS = 150;

const EPS = 1e-6;

/** Persisted or typed junk becomes 1; anything else is held inside 50-200 %. */
export function sanitizeZoom(v: unknown): number {
	if (typeof v !== 'number' || !Number.isFinite(v)) return 1;
	return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, v));
}

/** Next factor for `op`: the closest step above (in) or below (out), so an off-step value still moves. */
export function stepZoom(current: number, op: ZoomOp): number {
	const cur = sanitizeZoom(current);
	if (op === 'reset') return 1;
	if (op === 'in') return ZOOM_STEPS.find((s) => s > cur + EPS) ?? ZOOM_MAX;
	return [...ZOOM_STEPS].reverse().find((s) => s < cur - EPS) ?? ZOOM_MIN;
}

export function zoomPercent(f: number): number {
	return Math.round(sanitizeZoom(f) * 100);
}

/** Selector of the viewer area: the pointer or focus inside it routes zoom there. */
export const VIEWER_ZOOM_SELECTOR = '[data-zoom-viewer]';

/** Zoom that applies for the element under the pointer or in focus. */
export function zoomScopeFor(el: { closest(sel: string): unknown } | null | undefined): ZoomScope {
	return el?.closest?.(VIEWER_ZOOM_SELECTOR) ? 'viewer' : 'ui';
}

/** Same step function for both scopes, so the two feel identical. */
export const uiZoom = writable(1);
export const viewerZoom = writable(1);

// Why not webview zoom: WebKit page zoom leaves devicePixelRatio at 1, so xterm's 1x canvas
// would be stretched (blurry). Chrome scales with the CSS `zoom` property (`--ui-scale`, see
// `.ui-zoom` in theme.css) and the terminal scales through its font size.
function setScaleVar(f: number): void {
	if (typeof document !== 'undefined') document.documentElement.style.setProperty('--ui-scale', String(f));
}

/** xterm base font size in px: 13.34 gives an 8 px cell (13.333 would floor to 7). */
export const TERM_BASE_FONT = 13.34;
/** JetBrains Mono advance / em. */
const ADVANCE_EM = 0.6;

/**
 * Terminal font size for a zoom factor. xterm floors the cell width to whole device
 * pixels, so the size is chosen to land just above a whole advance width: every step
 * keeps glyphs and cells the same width (no smear).
 */
export function termFontSize(zoom: number): number {
	const cell = Math.max(4, Math.round(TERM_BASE_FONT * sanitizeZoom(zoom) * ADVANCE_EM));
	return Math.round((cell / ADVANCE_EM + 0.007) * 100) / 100;
}

let hintTimer: ReturnType<typeof setTimeout> | undefined;
/** Transient "Zoom 110%" pill text; null when hidden. */
export const zoomHint = writable<string | null>(null);
const HINT_MS = 1200;

function showHint(scope: ZoomScope, f: number): void {
	zoomHint.set(`${scope === 'viewer' ? 'Zoom viewer' : 'Zoom'} ${zoomPercent(f)}%`);
	clearTimeout(hintTimer);
	hintTimer = setTimeout(() => zoomHint.set(null), HINT_MS);
}

/** Applies the saved zoom values once, after the persisted state is restored. */
export function initZoom(ui: unknown, viewer: unknown): void {
	const u = sanitizeZoom(ui);
	viewerZoom.set(sanitizeZoom(viewer));
	uiZoom.set(u);
	setScaleVar(u);
}

/** One zoom change: store, scale variable (ui only), persistence and the hint. */
export function zoomBy(scope: ZoomScope, op: ZoomOp): void {
	if (scope === 'viewer') {
		const next = stepZoom(get(viewerZoom), op);
		viewerZoom.set(next);
		updatePrefs({ viewerZoom: next });
		showHint(scope, next);
		return;
	}
	const next = stepZoom(get(uiZoom), op);
	if (next !== get(uiZoom)) {
		setScaleVar(next);
		uiZoom.set(next);
		updatePrefs({ uiZoom: next });
	}
	showHint(scope, next);
}
