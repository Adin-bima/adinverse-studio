import { describe, expect, it } from 'vitest';
import { needsRestart, normalizeRenderMode, RENDER_MODES, settingsCommands, settingsModel } from './settings';

describe('settings model', () => {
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
		expect(linux[0].rows).toEqual(['ui-zoom', 'viewer-zoom', 'render-mode']);
		const other = settingsModel(false);
		expect(other.map((s) => s.id)).toEqual(['tampilan', 'umum', 'agent', 'memori']);
		expect(other[0].rows).toEqual(['ui-zoom', 'viewer-zoom']);
	});

	it('adds the palette command', () => {
		let n = 0;
		const [item] = settingsCommands(() => n++);
		expect([item.id, item.title]).toEqual(['action:settings.open', 'Buka pengaturan']);
		item.run();
		expect(n).toBe(1);
	});
});
