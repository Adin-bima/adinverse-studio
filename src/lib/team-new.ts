import type { Team, TeamKind, TeamSettingsView } from './api';
import { actionItem, type PaletteItem } from './palette';

export type TeamNewForm = { kind: TeamKind; epicKey: string; seniors: string[]; teamName?: string };

/** Seniors a bugfix team starts with (when they are on). */
const BUGFIX_SENIORS = ['senior-fe', 'senior-qa', 'senior-be'];

function isOn(v: TeamSettingsView, id: string): boolean {
	return v.settings.personas[id]?.enabled === true;
}

/** Seniors that are on, in catalog order. */
export function seniorChoices(v: TeamSettingsView): { id: string; label: string }[] {
	return v.personas.filter((p) => p.role === 'senior' && isOn(v, p.id)).map((p) => ({ id: p.id, label: p.label }));
}

/** Checked seniors when the dialog opens; with manual seniors the orchestrator picks them later. */
export function defaultSeniors(kind: TeamKind, v: TeamSettingsView): string[] {
	if (v.settings.manualSeniors) return [];
	const on = seniorChoices(v).map((s) => s.id);
	return kind === 'bugfix' ? on.filter((id) => BUGFIX_SENIORS.includes(id)) : on;
}

export function validateTeamNew(f: TeamNewForm, manualSeniors = false): string | null {
	if (f.kind === 'epic' && !f.epicKey.trim()) return 'Kunci epic wajib diisi';
	if (f.kind === 'bebas' && f.seniors.length === 0 && !manualSeniors) return 'Pilih minimal satu senior';
	return null;
}

/** Same rule as `sanitize_key` in the backend (the backend still validates). */
export function teamNameHint(f: TeamNewForm): string {
	if (f.kind === 'bugfix') return 'bugfix';
	if (f.kind === 'bebas') return f.teamName?.trim() ? f.teamName.trim().toLowerCase().replace(/[ _]/g, '-') : 'tim';
	return `epic-${f.epicKey.trim().toLowerCase().replace(/[ _]/g, '-')}`;
}

/** The orchestrator plus each senior, about half a GB each. */
export function estimateGb(f: TeamNewForm): string {
	const gb = (1 + f.seniors.length) * 0.5;
	return `≈ ${String(gb).replace('.', ',')} GB`;
}

/** One palette action per live team of `session`. */
export function closeTeamItems(
	teams: Team[],
	session: string | null,
	close: (session: string, name: string) => void
): PaletteItem[] {
	if (!session) return [];
	return teams
		.filter((t) => t.session === session && !t.closed)
		.map((t) => actionItem(`closeTeam:${session}/${t.name}`, `Tutup tim ${t.name}`, () => close(session, t.name)));
}
