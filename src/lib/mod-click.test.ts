import { expect, test } from 'vitest';
import { ModClicks, paneRow } from './mod-click';

const ev = (button: number, mods: { ctrl?: boolean; meta?: boolean } = {}, x = 10, y = 10) => ({
	button,
	ctrlKey: !!mods.ctrl,
	metaKey: !!mods.meta,
	x,
	y
});

test('a release is swallowed only when its press was', () => {
	const m = new ModClicks(false);
	// Plain press, Ctrl added before release: the release goes to xterm (no stuck selection).
	expect(m.down(ev(0))).toBe(false);
	expect(m.up(ev(0, { ctrl: true }))).toEqual({ swallow: false, open: false });
	expect(m.down(ev(0, { ctrl: true }))).toBe(true);
	expect(m.up(ev(0, { ctrl: true }))).toEqual({ swallow: true, open: true });
	// Ctrl+middle (X11 paste) is kept from xterm, but opens nothing.
	expect(m.down(ev(1, { ctrl: true }))).toBe(true);
	expect(m.up(ev(1, { ctrl: true }))).toEqual({ swallow: true, open: false });
	expect(m.click(1)).toBe(true);
	expect(m.click(1)).toBe(false);
});

test('a plain press clears a stale swallowed press; window release and blur clear too', () => {
	const m = new ModClicks(false);
	m.down(ev(0, { ctrl: true }));
	m.down(ev(0));
	expect(m.up(ev(0))).toEqual({ swallow: false, open: false });
	m.down(ev(0, { ctrl: true }));
	m.cancel(0);
	expect(m.up(ev(0, { ctrl: true }))).toEqual({ swallow: false, open: false });
	m.down(ev(1, { ctrl: true }));
	m.reset();
	expect(m.up(ev(1, { ctrl: true })).swallow).toBe(false);
});

test('opens only while the modifier is held and the pointer stayed put', () => {
	const m = new ModClicks(false);
	m.down(ev(0, { ctrl: true }, 10, 10));
	expect(m.up(ev(0, {}, 10, 10))).toEqual({ swallow: true, open: false });
	m.down(ev(0, { ctrl: true }, 10, 10));
	expect(m.up(ev(0, { ctrl: true }, 13, 12))).toEqual({ swallow: true, open: true });
	m.down(ev(0, { ctrl: true }, 10, 10));
	expect(m.up(ev(0, { ctrl: true }, 15, 10))).toEqual({ swallow: true, open: false });
	expect(m.click(0)).toBe(true);
});

test('macOS: Cmd opens, Ctrl+primary stays the secondary click', () => {
	const m = new ModClicks(true);
	expect(m.down(ev(0, { ctrl: true }))).toBe(false);
	expect(m.down(ev(0, { meta: true }))).toBe(true);
	expect(m.up(ev(0, { meta: true }))).toEqual({ swallow: true, open: true });
});

test('viewport rows map to pane rows; scrollback rows have none', () => {
	expect(paneRow(0, 0, 5)).toBe(5);
	expect(paneRow(100, 100, 5)).toBe(5);
	expect(paneRow(90, 100, 5)).toBeNull();
	expect(paneRow(90, 100, 12)).toBe(2);
});
