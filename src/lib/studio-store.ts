import { writable } from 'svelte/store';
import * as api from './api';
import type { Team, TeamSettingsView } from './api';

export const teamFeature = writable(false);
export const personaLabels = writable<Record<string, string>>({});
export const teams = writable<Team[]>([]);

/** Persona id to label. */
export function labelsOf(v: TeamSettingsView): Record<string, string> {
	return Object.fromEntries(v.personas.map((p) => [p.id, p.label]));
}

/** The teams of a `TeamsFile` or of a `teams-changed` payload; anything else is empty. */
export function teamsOf(v: { teams?: Team[] } | null | undefined): Team[] {
	return Array.isArray(v?.teams) ? v.teams : [];
}

export async function refreshTeamFeature(): Promise<void> {
	try {
		const v = await api.teamSettingsGet();
		teamFeature.set(v.settings.enabled);
		personaLabels.set(labelsOf(v));
	} catch {
		teamFeature.set(false);
	}
}

export async function initStudio(): Promise<() => void> {
	// Listen first so a change between the read and the listener is not lost.
	const unlisten = await api.onTeams((v) => teams.set(teamsOf(v)));
	await refreshTeamFeature();
	try {
		teams.set(teamsOf(await api.teamsList()));
	} catch {
		/* the event fills it later */
	}
	return unlisten;
}
