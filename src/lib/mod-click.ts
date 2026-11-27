import { swallowsMouse } from './term-links';

export type MouseInfo = { button: number; ctrlKey: boolean; metaKey: boolean; x: number; y: number };

/** Farthest the pointer may move between press and release for a Ctrl/Cmd click to open a link. */
export const CLICK_SLOP = 4;

/**
 * Ctrl/Cmd clicks on the terminal, kept from xterm (and so from herdr and the pane program).
 * A release, click or auxclick is kept only when its press was; a release opens a link only
 * while the modifier is still held and the pointer stayed within `CLICK_SLOP` px.
 */
export class ModClicks {
	private pressed = new Map<number, { x: number; y: number }>();
	// Buttons whose release was swallowed; their following click/auxclick is swallowed too.
	private released = new Set<number>();

	constructor(private mac: boolean) {}

	/** A press on the terminal: true when it is ours (swallow it). */
	down(e: MouseInfo): boolean {
		this.released.delete(e.button);
		if (!swallowsMouse(e, this.mac)) {
			this.pressed.delete(e.button);
			return false;
		}
		this.pressed.set(e.button, { x: e.x, y: e.y });
		return true;
	}

	/** A release on the terminal: swallow only when its press was swallowed; open a link only for a still-modified, unmoved primary click. */
	up(e: MouseInfo): { swallow: boolean; open: boolean } {
		const p = this.pressed.get(e.button);
		if (!p) return { swallow: false, open: false };
		this.pressed.delete(e.button);
		this.released.add(e.button);
		const mod = this.mac ? e.metaKey : e.ctrlKey || e.metaKey;
		const still = Math.hypot(e.x - p.x, e.y - p.y) <= CLICK_SLOP;
		return { swallow: true, open: e.button === 0 && mod && still };
	}

	/** `click` / `auxclick`: swallowed when it follows a swallowed release of that button. */
	click(button: number): boolean {
		return this.released.delete(button);
	}

	/** A release elsewhere (outside the terminal) ends that press. */
	cancel(button: number): void {
		this.pressed.delete(button);
		this.released.delete(button);
	}

	/** Window blur: no press survives. */
	reset(): void {
		this.pressed.clear();
		this.released.clear();
	}
}

/**
 * Row of a pane (as the layout counts it) for a viewport row: xterm's buffer line is
 * `viewportY + row`; lines above the live screen (`baseY`) have no pane, so null.
 */
export function paneRow(viewportY: number, baseY: number, row: number): number | null {
	const r = viewportY + row - baseY;
	return r >= 0 ? r : null;
}
