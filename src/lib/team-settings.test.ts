import { describe, expect, it } from 'vitest';
import type { InstallReport, PersonaRow, PresetValues, TeamSettings, TeamSettingsView } from './api';
import { applyPreset, fromTeamForm, personaRows, presetLabel, reportLines, toTeamForm, toggleAllow } from './team-settings';

const settings: TeamSettings = {
	version: 1,
	enabled: true,
	personas: {
		'senior-fe': { enabled: true, model: 'opus' },
		'fe-assistant': { enabled: false, model: '' }
	},
	assistantLimits: { fe: 10, qa: 10, be: 5, product: 2 },
	totalAssistants: 12,
	teamLimit: 3,
	manualSeniors: false,
	configDirs: [
		{ path: '/h/.claude', selected: true },
		{ path: '/h/.claude-kerja', selected: false }
	],
	projectFiles: { '/r/app': '/r/app/STUDIO.md' },
	projectConfigDirs: { '/r/app': '/h/.claude-kerja' },
	assistantModes: { fe: 'subagent' },
	autoAllow: {}
};

const preset = (over: Partial<PresetValues>): PresetValues => ({
	teamLimit: 3,
	assistantLimits: { fe: 10, qa: 10, be: 5, product: 2 },
	totalAssistants: 12,
	heavySlots: 2,
	browserSlots: 4,
	manualSeniors: false,
	...over
});

const view: TeamSettingsView = {
	settings,
	heavySlots: 2,
	browserSlots: 4,
	totalMb: 31846,
	nominalGb: 32,
	suggested: 'kuat',
	presets: {
		ringan: preset({
			teamLimit: 1,
			assistantLimits: { fe: 2, qa: 2, be: 1, product: 1 },
			totalAssistants: 2,
			heavySlots: 1,
			browserSlots: 1,
			manualSeniors: true
		}),
		kuat: preset({})
	},
	configDirs: [
		{ path: '/h/.claude', label: '~/.claude', exists: true, source: 'default', selected: true },
		{ path: '/h/.claude-kerja', label: '~/.claude-kerja', exists: false, source: 'found', selected: false }
	],
	personas: [
		{ id: 'senior-fe', label: 'Senior FE', role: 'senior', field: 'fe', senior: null },
		{ id: 'fe-assistant', label: 'Asisten FE', role: 'assistant', field: 'fe', senior: 'senior-fe' }
	]
};

describe('toTeamForm / fromTeamForm', () => {
	it('round-trips without changes', () => {
		const r = fromTeamForm(toTeamForm(view), settings);
		expect(r).toEqual({ ok: true, settings, heavySlots: 2, browserSlots: 4 });
	});

	it('reads and writes assistant modes', () => {
		const f = toTeamForm(view);
		expect(f.modes).toEqual({ fe: 'subagent', qa: 'pane', be: 'pane', product: 'pane' });
		f.modes.fe = 'pane';
		f.modes.qa = 'subagent';
		const r = fromTeamForm(f, settings);
		expect(r.ok && r.settings.assistantModes).toEqual({ qa: 'subagent' });
	});

	it('rejects out-of-range numbers with the backend messages', () => {
		const f = toTeamForm(view);
		f.limits.fe = '11';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Batas asisten fe harus 0 sampai 10' });
		f.limits.fe = '1';
		f.total = '41';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Total asisten harus 0 sampai 40' });
		f.total = '12';
		f.teams = '0';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Batas tim harus 1 sampai 5' });
		f.teams = '3';
		f.heavy = '9';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Slot heavy harus 1 sampai 8' });
		f.heavy = '2';
		f.browser = 'x';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Slot browser harus 1 sampai 8' });
	});

	it('drops project rows without a repo and requires absolute paths', () => {
		const f = toTeamForm(view);
		f.projects.push({ repo: '  ', file: '/x/STUDIO.md', configDir: '', allow: [] });
		const ok = fromTeamForm(f, settings);
		expect(ok.ok && ok.settings.projectFiles).toEqual(settings.projectFiles);
		f.projects[0].file = 'STUDIO.md';
		expect(fromTeamForm(f, settings)).toEqual({ ok: false, error: 'Path project harus absolut' });
	});
});

describe('applyPreset', () => {
	it('copies the Ringan numbers into the form', () => {
		const f = applyPreset(toTeamForm(view), view.presets.ringan);
		expect(f.teams).toBe('1');
		expect(f.limits.be).toBe('1');
		expect(f.heavy).toBe('1');
		expect(f.manualSeniors).toBe(true);
		expect(f.total).toBe('2');
	});
});

describe('applyPreset modes', () => {
	it('keeps assistant modes when applying a preset', () => {
		const f = applyPreset(toTeamForm(view), view.presets.ringan);
		expect(f.modes).toEqual({ fe: 'subagent', qa: 'pane', be: 'pane', product: 'pane' });
	});
});

describe('presetLabel', () => {
	it('names RAM, class and suggestion', () => {
		const l = presetLabel(view);
		expect(l).toBe('RAM terbaca 31,1 GB (kelas 32 GB) · disarankan Kuat');
	});
	it('handles unknown RAM', () => {
		expect(presetLabel({ ...view, totalMb: null, nominalGb: null, suggested: 'sedang' })).toBe(
			'RAM tidak terbaca · disarankan Sedang'
		);
	});
});

describe('reportLines', () => {
	it('summarises each dir and lists failures', () => {
		const it = (dir: string, file: string, action: InstallReport['items'][0]['action'], message: string | null = null) => ({
			dir,
			file,
			action,
			message
		});
		const r: InstallReport = {
			items: [
				...Array.from({ length: 11 }, (_, i) => it('/h/.claude', `studio-a${i}.md`, 'written')),
				it('/h/.claude', 'studio-senior-fe.md', 'foreign', 'milik user, tidak diubah'),
				it('/h/.claude', 'settings.json', 'written'),
				it('/h/.claude', 'mcp', 'written'),
				it('/h/.claude-kerja', 'studio-x.md', 'removed'),
				it('/h/.claude-kerja', 'settings.json', 'failed', 'Konfigurasi tidak bisa dibaca')
			]
		};
		expect(reportLines(r, { '/h/.claude': '~/.claude', '/h/.claude-kerja': '~/.claude-kerja' })).toEqual([
			'~/.claude: 11 ditulis, 0 dihapus, 1 milik user, MCP ok',
			'~/.claude-kerja: 0 ditulis, 1 dihapus, 0 milik user',
			'/h/.claude-kerja/settings.json: Konfigurasi tidak bisa dibaca'
		]);
	});
});

describe('personaRows', () => {
	const row = (id: string, role: PersonaRow['role'], senior: string | null = null): PersonaRow => ({
		id,
		label: id,
		role,
		field: null,
		senior
	});

	it('puts the orchestrator first and each assistant under its senior', () => {
		const rows = personaRows({
			...view,
			personas: [
				row('fe-assistant', 'assistant', 'senior-fe'),
				row('senior-fe', 'senior'),
				row('senior-designer', 'senior'),
				row('studio-orchestrator', 'orchestrator'),
				row('qa-assistant', 'assistant', 'senior-qa'),
				row('senior-qa', 'senior')
			]
		});
		expect(rows.map((r) => [r.id, r.indent])).toEqual([
			['studio-orchestrator', false],
			['senior-fe', false],
			['fe-assistant', true],
			['senior-designer', false],
			['senior-qa', false],
			['qa-assistant', true]
		]);
	});
});

describe('autoAllow', () => {
	it('roundtrip', () => {
		const base = { ...settings, autoAllow: { '/r/app': ['push', 'pr'] } };
		const f = toTeamForm({ ...view, settings: base });
		expect(f.projects.find((p) => p.repo === '/r/app')?.allow).toEqual(['push', 'pr']);
		const r = fromTeamForm(f, base);
		expect(r.ok && r.settings.autoAllow).toEqual({ '/r/app': ['push', 'pr'] });
	});

	it('toggle_merge_release_confirms', () => {
		const f = toTeamForm(view);
		const on = toggleAllow(f, '/r/app', 'merge-release', true);
		expect(on.confirm).toBe('merge-release menggabungkan ke branch rilis tanpa kamu. Izinkan?');
		expect(on.form.projects[0].allow).toContain('merge-release');
		const push = toggleAllow(f, '/r/app', 'push', true);
		expect(push.confirm).toBeUndefined();
		expect(toggleAllow(push.form, '/r/app', 'push', true).form.projects[0].allow).toEqual(['push']);
		expect(toggleAllow(push.form, '/r/app', 'push', false).form.projects[0].allow).toEqual([]);
		expect(toggleAllow(f, '/r/app', 'merge-release', false).confirm).toBeUndefined();
	});
});
