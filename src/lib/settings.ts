import { actionItem, type PaletteItem } from './palette';

export type RenderMode = 'default' | 'no-dmabuf' | 'cpu' | 'no-compositing';

export const RENDER_MODES: { id: RenderMode; label: string; hint: string }[] = [
	{ id: 'default', label: 'Bawaan', hint: '' },
	{
		id: 'no-dmabuf',
		label: 'Matikan DMA-BUF',
		hint: 'Perbaiki layar kosong/berkedip di beberapa GPU'
	},
	{ id: 'cpu', label: 'Render CPU', hint: 'Paling kompatibel, lebih berat' },
	{ id: 'no-compositing', label: 'Matikan compositing', hint: 'Pilihan terakhir' }
];

/** Unknown or missing values become `default`, like the backend. */
export function normalizeRenderMode(v: unknown): RenderMode {
	return RENDER_MODES.find((m) => m.id === v)?.id ?? 'default';
}

export type TerminalRenderer = 'auto' | 'webgl' | 'dom';

export const TERMINAL_RENDERERS: { id: TerminalRenderer; label: string; hint: string }[] = [
	{ id: 'auto', label: 'Otomatis', hint: 'DOM di Linux, WebGL di macOS/Windows' },
	{ id: 'webgl', label: 'WebGL', hint: 'GPU' },
	{ id: 'dom', label: 'DOM', hint: 'Paling responsif di Linux' }
];

/** Visible heading and description of each radio group in the settings dialog. */
export const SETTING_GROUPS = {
	terminalRenderer: { title: 'Renderer terminal', hint: 'Cara terminal digambar. Berlaku langsung.' },
	renderMode: { title: 'Mode render jendela (Linux)', hint: 'Pengaturan WebKitGTK untuk seluruh jendela. Perlu mulai ulang.' }
} as const;

/** Unknown or missing values become `auto`, like the backend. */
export function normalizeTerminalRenderer(v: unknown): TerminalRenderer {
	return TERMINAL_RENDERERS.find((r) => r.id === v)?.id ?? 'auto';
}

/** Whether the terminal uses the WebGL renderer; `auto` skips it on Linux (WebKitGTK delays frames). */
export function useWebgl(pref: unknown, linux: boolean): boolean {
	const p = normalizeTerminalRenderer(pref);
	return p === 'auto' ? !linux : p === 'webgl';
}

/** Only a real `true` turns smooth scrolling on, like the backend. */
export const normalizeSmoothScroll = (v: unknown): boolean => v === true;

export const isLinux = (): boolean => navigator.platform.startsWith('Linux');

/** The restart banner shows when the saved mode is not the one the app started with. */
export function needsRestart(saved: unknown, atLaunch: string | null): boolean {
	return atLaunch !== null && normalizeRenderMode(saved) !== normalizeRenderMode(atLaunch);
}

export type SettingsSection = { id: 'tampilan' | 'umum' | 'agent' | 'memori'; title: string; rows: string[] };

/** Sections and their rows; the render row exists on Linux only. */
export function settingsModel(linux: boolean): SettingsSection[] {
	return [
		{ id: 'tampilan', title: 'Tampilan', rows: ['ui-zoom', 'viewer-zoom', 'terminal-renderer', ...(linux ? ['smooth-scroll', 'render-mode'] : [])] },
		{ id: 'umum', title: 'Umum', rows: ['autostart', 'format-on-save'] },
		{ id: 'agent', title: 'Agent & MCP', rows: ['mcp-install'] },
		{ id: 'memori', title: 'Batas memori', rows: ['limits'] }
	].filter((s) => s.rows.length > 0) as SettingsSection[];
}

export function settingsCommands(open: () => void): PaletteItem[] {
	return [actionItem('settings.open', 'Buka pengaturan', open)];
}
