import { readFileSync } from 'node:fs';
import { describe, expect, test } from 'vitest';

const read = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url), 'utf8');

describe('terminal stays out of CSS-zoomed ancestors', () => {
	const app = read('App.svelte');
	test('only sibling panels carry ui-zoom in App', () => {
		const tagged = app.split('\n').filter((l) => /\bui-zoom\b/.test(l) && /class=/.test(l));
		expect(tagged.length).toBe(2);
		expect(tagged.some((l) => l.includes('sidebar-wrap'))).toBe(true);
		expect(tagged.some((l) => l.includes('explorer-slot'))).toBe(true);
	});
	test('terminal ancestors (app, body, main, held, terminals) are not zoomed', () => {
		for (const cls of ['app', 'body', 'main', 'held', 'terminals']) {
			const m = new RegExp(`class="${cls}\\b[^"]*"`).exec(app);
			expect(m, cls).not.toBeNull();
			expect(m![0]).not.toContain('ui-zoom');
		}
	});
	test('terminal-side components never set zoom (any class form)', () => {
		for (const f of ['TerminalHost', 'PaneMenuLayer', 'StoppedPanel']) {
			expect(read(`components/${f}.svelte`), f).not.toMatch(/ui-zoom|\bzoom:/);
		}
	});
	test('App uses no dynamic ui-zoom forms', () => {
		expect(app).not.toMatch(/class:ui-zoom/);
		for (const m of app.matchAll(/class=\{[^}]*\}/g)) expect(m[0]).not.toContain('ui-zoom');
	});
});

describe('overlays scale with the UI zoom', () => {
	test('every dialog, popover and menu root carries ui-zoom', () => {
		const overlays = [
			'CommandPalette',
			'ConfirmDialog',
			'ContextMenu',
			'FileSearch',
			'LimitDialog',
			'McpInstallDialog',
			'MentionPopover',
			'NotificationCenter',
			'SaveLayoutDialog',
			'SettingsDialog'
		];
		for (const f of overlays) expect(read(`components/${f}.svelte`), f).toMatch(/class="[^"]*\bui-zoom\b/);
	});
});
