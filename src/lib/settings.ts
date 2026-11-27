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

export const isLinux = (): boolean => navigator.platform.startsWith('Linux');

/** The restart banner shows when the saved mode is not the one the app started with. */
export function needsRestart(saved: unknown, atLaunch: string | null): boolean {
	return atLaunch !== null && normalizeRenderMode(saved) !== normalizeRenderMode(atLaunch);
}

export type SettingsSection = { id: 'tampilan' | 'umum' | 'agent' | 'memori'; title: string; rows: string[] };

/** Sections and their rows; the render row exists on Linux only. */
export function settingsModel(linux: boolean): SettingsSection[] {
	return [
		{ id: 'tampilan', title: 'Tampilan', rows: ['ui-zoom', 'viewer-zoom', ...(linux ? ['render-mode'] : [])] },
		{ id: 'umum', title: 'Umum', rows: ['autostart'] },
		{ id: 'agent', title: 'Agent & MCP', rows: ['mcp-install'] },
		{ id: 'memori', title: 'Batas memori', rows: ['limits'] }
	].filter((s) => s.rows.length > 0) as SettingsSection[];
}

export function settingsCommands(open: () => void): PaletteItem[] {
	return [actionItem('settings.open', 'Buka pengaturan', open)];
}
