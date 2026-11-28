import { describe, expect, test, vi } from 'vitest';
import type { Team, TeamSettingsView } from './api';
import { closeTeamItems, defaultSeniors, estimateGb, teamNameHint, validateTeamNew } from './team-new';

const row = (id: string, role: 'orchestrator' | 'senior' | 'assistant') => ({
	id,
	label: id,
	role,
	field: null,
	senior: null
});
const view = (manualSeniors: boolean): TeamSettingsView =>
	({
		settings: {
			manualSeniors,
			personas: {
				'senior-fe': { enabled: true, model: '' },
				'senior-be': { enabled: true, model: '' },
				'senior-qa': { enabled: true, model: '' },
				'senior-designer': { enabled: false, model: '' },
				orchestrator: { enabled: true, model: '' }
			}
		},
		personas: [
			row('orchestrator', 'orchestrator'),
			row('senior-fe', 'senior'),
			row('senior-be', 'senior'),
			row('senior-qa', 'senior'),
			row('senior-designer', 'senior')
		]
	}) as unknown as TeamSettingsView;

describe('defaultSeniors', () => {
	test('epic: every senior that is on', () => {
		expect(defaultSeniors('epic', view(false))).toEqual(['senior-fe', 'senior-be', 'senior-qa']);
	});
	test('bugfix: only fe, qa and be that are on', () => {
		expect(defaultSeniors('bugfix', view(false)).sort()).toEqual(['senior-be', 'senior-fe', 'senior-qa']);
		const v = view(false);
		v.settings.personas['senior-qa'].enabled = false;
		expect(defaultSeniors('bugfix', v).sort()).toEqual(['senior-be', 'senior-fe']);
	});
	test('bebas: every senior that is on, like epic', () => {
		expect(defaultSeniors('bebas', view(false))).toEqual(['senior-fe', 'senior-be', 'senior-qa']);
		expect(defaultSeniors('bebas', view(true))).toEqual([]);
	});
	test('manual seniors: none', () => {
		expect(defaultSeniors('epic', view(true))).toEqual([]);
		expect(defaultSeniors('bugfix', view(true))).toEqual([]);
	});
});

test('validateTeamNew requires an epic key only for epic', () => {
	expect(validateTeamNew({ kind: 'epic', epicKey: '  ', seniors: [] })).toBe('Kunci epic wajib diisi');
	expect(validateTeamNew({ kind: 'epic', epicKey: 'toko', seniors: [] })).toBeNull();
	expect(validateTeamNew({ kind: 'bugfix', epicKey: '', seniors: [] })).toBeNull();
});

test('validateTeamNew needs at least one senior for bebas', () => {
	expect(validateTeamNew({ kind: 'bebas', epicKey: '', seniors: [] })).toBe('Pilih minimal satu senior');
	expect(validateTeamNew({ kind: 'bebas', epicKey: '', seniors: [] }, true)).toBeNull();
	expect(validateTeamNew({ kind: 'bebas', epicKey: '', seniors: ['senior-fe'] })).toBeNull();
});

test('teamNameHint for bebas', () => {
	expect(teamNameHint({ kind: 'bebas', epicKey: '', seniors: [] })).toBe('tim');
	expect(teamNameHint({ kind: 'bebas', epicKey: 'x', seniors: [], teamName: ' Proyek Saya ' })).toBe('proyek-saya');
});

test('teamNameHint follows sanitize_key', () => {
	expect(teamNameHint({ kind: 'epic', epicKey: 'Toko Baru', seniors: [] })).toBe('epic-toko-baru');
	expect(teamNameHint({ kind: 'epic', epicKey: ' a_b ', seniors: [] })).toBe('epic-a-b');
	expect(teamNameHint({ kind: 'bugfix', epicKey: 'x', seniors: [] })).toBe('bugfix');
});

test('estimateGb uses a decimal comma', () => {
	const f = (n: number) => ({ kind: 'epic' as const, epicKey: 'a', seniors: Array(n).fill('s') });
	expect(estimateGb(f(3))).toBe('≈ 2 GB');
	expect(estimateGb(f(5))).toBe('≈ 3 GB');
	expect(estimateGb(f(2))).toBe('≈ 1,5 GB');
	expect(estimateGb(f(0))).toBe('≈ 0,5 GB');
});

test('closeTeamItems: one action per live team of the session', () => {
	const t = (name: string, session: string, closed = false) => ({ name, session, closed }) as unknown as Team;
	const run = vi.fn();
	const items = closeTeamItems([t('epic-a', 'dev'), t('bugfix', 'dev', true), t('epic-b', 'other')], 'dev', run);
	expect(items.map((i) => [i.id, i.title])).toEqual([['action:closeTeam:dev/epic-a', 'Tutup tim epic-a']]);
	items[0].run();
	expect(run).toHaveBeenCalledWith('dev', 'epic-a');
});
