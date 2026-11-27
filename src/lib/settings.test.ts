import { describe, expect, it } from 'vitest';
import { needsRestart, normalizeSmoothScroll, normalizeRenderMode, normalizeTerminalRenderer, useWebgl, RENDER_MODES, settingsCommands, settingsModel, SETTING_GROUPS, TERMINAL_RENDERERS } from './settings';

describe('settings model', () => {
	it('treats only true as smooth scroll on', () => {
		expect(normalizeSmoothScroll(true)).toBe(true);
		expect(normalizeSmoothScroll('true')).toBe(false);
		expect(normalizeSmoothScroll(undefined)).toBe(false);
	});

	it('normalizes render modes leniently', () => {
		expect(normalizeRenderMode('cpu')).toBe('cpu');
		expect(normalizeRenderMode('warp')).toBe('default');
		expect(normalizeRenderMode(undefined)).toBe('default');
		expect(RENDER_MODES.map((m) => m.id)).toEqual(['default', 'no-dmabuf', 'cpu', 'no-compositing']);
	});

	it('asks for a restart only when the mode differs from launch', () => {
		expect(needsRestart('cpu', 'default')).toBe(true);
		expect(needsRestart('cpu', 'cpu')).toBe(false);
		expect(needsRestart('junk', 'default')).toBe(false);
		expect(needsRestart('cpu', null)).toBe(false);
	});

	it('lists the zoom rows everywhere and the render row on Linux only', () => {
		const linux = settingsModel(true);
		expect(linux.map((s) => s.id)).toEqual(['tampilan', 'umum', 'agent', 'memori']);
		expect(linux[0].rows).toEqual(['ui-zoom', 'viewer-zoom', 'terminal-renderer', 'smooth-scroll', 'render-mode']);
		const other = settingsModel(false);
		expect(other.map((s) => s.id)).toEqual(['tampilan', 'umum', 'agent', 'memori']);
		expect(other[0].rows).toEqual(['ui-zoom', 'viewer-zoom', 'terminal-renderer']);
		expect(other[1].rows).toEqual(['autostart', 'format-on-save']);
	});

	it('picks the terminal renderer', () => {
		expect(useWebgl('auto', true)).toBe(false);
		expect(useWebgl('auto', false)).toBe(true);
		expect(useWebgl('webgl', true)).toBe(true);
		expect(useWebgl('dom', false)).toBe(false);
		expect(useWebgl('junk', true)).toBe(false);
		expect(useWebgl(undefined, false)).toBe(true);
		expect(normalizeTerminalRenderer('junk')).toBe('auto');
		expect(normalizeTerminalRenderer('dom')).toBe('dom');
	});

	it('adds the palette command', () => {
		let n = 0;
		const [item] = settingsCommands(() => n++);
		expect([item.id, item.title]).toEqual(['action:settings.open', 'Buka pengaturan']);
		item.run();
		expect(n).toBe(1);
	});
});

it('radio groups have a heading and a description', () => {
	expect(SETTING_GROUPS.terminalRenderer).toEqual({ title: 'Renderer terminal', hint: 'Cara terminal digambar. Berlaku langsung.' });
	expect(SETTING_GROUPS.renderMode.title).toBe('Mode render jendela (Linux)');
	expect(SETTING_GROUPS.renderMode.hint).toBe('Pengaturan WebKitGTK untuk seluruh jendela. Perlu mulai ulang.');
	expect(TERMINAL_RENDERERS.map((r) => r.id)).toEqual(['auto', 'webgl', 'dom']);
});
