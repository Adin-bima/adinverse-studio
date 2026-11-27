import { get } from 'svelte/store';
import { uiZoom } from './zoom';

/**
 * Global UI zoom is the CSS `zoom` property on `.ui-zoom` roots (never on the terminal).
 * Pointer coordinates are viewport pixels, while lengths set on a zoomed element are
 * multiplied by the zoom. These helpers convert between the two.
 */

export type Box = { left: number; top: number; right: number; bottom: number; width: number; height: number };
/**
 * What `getBoundingClientRect` reports for an element inside a zoomed ancestor:
 * `viewport` = real viewport pixels (standardized zoom), `layout` = pixels divided by
 * the zoom (legacy WebKit). Detected once at runtime, see `rectMode`.
 */
export type RectMode = 'viewport' | 'layout';

/** Pointer movement `dx` (viewport px) as a length in the zoomed panel's own px. */
export function dragDelta(dx: number, scale: number): number {
	return dx / safe(scale);
}

/** A viewport position or size as the px value to set on an element inside zoom `scale`. */
export function toLayout(v: number, scale: number): number {
	return v / safe(scale);
}

/** A rect measured on an element inside zoom `scale`, expressed in viewport pixels. */
export function toViewportRect(r: Box, scale: number, mode: RectMode): Box {
	const k = mode === 'layout' ? safe(scale) : 1;
	return {
		left: r.left * k,
		top: r.top * k,
		right: r.right * k,
		bottom: r.bottom * k,
		width: r.width * k,
		height: r.height * k
	};
}

function safe(scale: number): number {
	return Number.isFinite(scale) && scale > 0 ? scale : 1;
}

let mode: RectMode | null = null;

/** Probes the engine with a zoomed 100 px box; cached. */
export function rectMode(): RectMode {
	if (mode) return mode;
	if (typeof document === 'undefined') return 'viewport';
	const probe = document.createElement('div');
	probe.style.cssText = 'position:fixed;left:0;top:0;width:100px;height:10px;zoom:2;visibility:hidden;pointer-events:none';
	document.body.appendChild(probe);
	const w = probe.getBoundingClientRect().width;
	probe.remove();
	mode = w > 150 ? 'viewport' : 'layout';
	return mode;
}

/** Zoom that applies to `el`: the UI zoom when it sits inside a `.ui-zoom` root, else 1. */
export function scaleFor(el: Element | null | undefined): number {
	return el?.closest?.('.ui-zoom') ? get(uiZoom) : 1;
}

/** `getBoundingClientRect` of `el` in viewport pixels, whatever the engine reports. */
export function viewportRect(el: Element): Box {
	return toViewportRect(el.getBoundingClientRect(), scaleFor(el), rectMode());
}
