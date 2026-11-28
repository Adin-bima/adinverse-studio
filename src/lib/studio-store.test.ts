import { describe, expect, test } from 'vitest';
import type { Team, TeamSettingsView } from './api';
import { labelsOf, teamsOf } from './studio-store';

describe('labels_of', () => {
	test('maps persona id to label', () => {
		const v = {
			personas: [
				{ id: 'senior-fe', label: 'Senior FE', role: 'senior', field: null, senior: null },
				{ id: 'asisten-ui', label: 'Asisten UI', role: 'assistant', field: null, senior: 'senior-fe' }
			]
		} as unknown as TeamSettingsView;
		expect(labelsOf(v)).toEqual({ 'senior-fe': 'Senior FE', 'asisten-ui': 'Asisten UI' });
	});
});

describe('teams_of', () => {
	const t = { name: 'epic-toko' } as Team;
	test('unwraps the file and the event payload', () => {
		expect(teamsOf({ version: 1, teams: [t] })).toEqual([t]);
		expect(teamsOf({ teams: [t] })).toEqual([t]);
	});
	test('missing or broken input gives an empty list', () => {
		expect(teamsOf(null)).toEqual([]);
		expect(teamsOf({} as never)).toEqual([]);
	});
});
