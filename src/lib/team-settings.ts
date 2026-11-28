import type { AssistantMode, InstallReport, PersonaRow, PresetValues, TeamSettings, TeamSettingsView } from './api';

const FIELDS = ['fe', 'qa', 'be', 'product'] as const;
type Field = (typeof FIELDS)[number];

export type TeamForm = {
	enabled: boolean;
	personas: Record<string, { enabled: boolean; model: string }>;
	limits: Record<Field, string>;
	modes: Record<Field, AssistantMode>;
	total: string;
	teams: string;
	heavy: string;
	browser: string;
	manualSeniors: boolean;
	dirs: { path: string; label: string; selected: boolean; exists: boolean }[];
	projects: { repo: string; file: string; configDir: string; allow: string[] }[];
};

export type TeamFormResult =
	| { ok: true; settings: TeamSettings; heavySlots: number; browserSlots: number }
	| { ok: false; error: string };

const limitsOf = (m: Record<string, number>): Record<Field, string> => ({
	fe: String(m.fe ?? 0),
	qa: String(m.qa ?? 0),
	be: String(m.be ?? 0),
	product: String(m.product ?? 0)
});

const modesOf = (m: Record<string, AssistantMode> | undefined): Record<Field, AssistantMode> => ({
	fe: m?.fe ?? 'pane',
	qa: m?.qa ?? 'pane',
	be: m?.be ?? 'pane',
	product: m?.product ?? 'pane'
});

export function toTeamForm(v: TeamSettingsView): TeamForm {
	const s = v.settings;
	return {
		enabled: s.enabled,
		personas: Object.fromEntries(
			v.personas.map((p) => [p.id, { enabled: s.personas[p.id]?.enabled ?? true, model: s.personas[p.id]?.model ?? '' }])
		),
		limits: limitsOf(s.assistantLimits),
		modes: modesOf(s.assistantModes),
		total: String(s.totalAssistants),
		teams: String(s.teamLimit),
		heavy: String(v.heavySlots),
		browser: String(v.browserSlots),
		manualSeniors: s.manualSeniors,
		dirs: v.configDirs.map((d) => ({ path: d.path, label: d.label, selected: d.selected, exists: d.exists })),
		projects: Object.keys(s.projectFiles)
			.concat(Object.keys(s.projectConfigDirs).filter((k) => !(k in s.projectFiles)))
			.concat(Object.keys(s.autoAllow ?? {}).filter((k) => !(k in s.projectFiles) && !(k in s.projectConfigDirs)))
			.map((repo) => ({
				repo,
				file: s.projectFiles[repo] ?? '',
				configDir: s.projectConfigDirs[repo] ?? '',
				allow: [...(s.autoAllow?.[repo] ?? [])]
			}))
	};
}

/** Whole number in `lo..=hi`, or null. */
function int(text: string, lo: number, hi: number): number | null {
	const t = text.trim();
	if (!/^\d+$/.test(t)) return null;
	const n = Number(t);
	return n >= lo && n <= hi ? n : null;
}

const isAbsolute = (p: string) => p.startsWith('/') || /^[A-Za-z]:[\\/]/.test(p) || p.startsWith('\\\\');

/** Same bounds and messages as the backend, so a bad value is caught before any write. */
export function fromTeamForm(f: TeamForm, base: TeamSettings): TeamFormResult {
	const assistantLimits: Record<string, number> = {};
	for (const k of FIELDS) {
		const n = int(f.limits[k], 0, 10);
		if (n === null) return { ok: false, error: `Batas asisten ${k} harus 0 sampai 10` };
		assistantLimits[k] = n;
	}
	const assistantModes: Record<string, AssistantMode> = {};
	for (const k of FIELDS) if (f.modes[k] === 'subagent') assistantModes[k] = 'subagent';
	const total = int(f.total, 0, 40);
	if (total === null) return { ok: false, error: 'Total asisten harus 0 sampai 40' };
	const teams = int(f.teams, 1, 5);
	if (teams === null) return { ok: false, error: 'Batas tim harus 1 sampai 5' };
	const heavy = int(f.heavy, 1, 8);
	if (heavy === null) return { ok: false, error: 'Slot heavy harus 1 sampai 8' };
	const browser = int(f.browser, 1, 8);
	if (browser === null) return { ok: false, error: 'Slot browser harus 1 sampai 8' };

	const projectFiles: Record<string, string> = {};
	const projectConfigDirs: Record<string, string> = {};
	const autoAllow: Record<string, string[]> = {};
	for (const p of f.projects) {
		const repo = p.repo.trim();
		if (repo === '') continue;
		const file = p.file.trim();
		const dir = p.configDir.trim();
		if (![repo, file, dir].every((x) => x === '' || isAbsolute(x))) return { ok: false, error: 'Path project harus absolut' };
		if (file !== '') projectFiles[repo] = file;
		if (dir !== '') projectConfigDirs[repo] = dir;
		if (p.allow.length > 0) autoAllow[repo] = [...new Set([...(autoAllow[repo] ?? []), ...p.allow])];
	}

	return {
		ok: true,
		heavySlots: heavy,
		browserSlots: browser,
		settings: {
			...base,
			enabled: f.enabled,
			personas: Object.fromEntries(Object.entries(f.personas).map(([id, p]) => [id, { enabled: p.enabled, model: p.model }])),
			assistantLimits,
			assistantModes,
			totalAssistants: total,
			teamLimit: teams,
			manualSeniors: f.manualSeniors,
			configDirs: f.dirs.map((d) => ({ path: d.path, selected: d.selected })),
			projectFiles,
			projectConfigDirs,
			autoAllow
		}
	};
}

/** Adds or removes one allowed target; turning on `merge-release` asks for confirmation first. */
export function toggleAllow(f: TeamForm, repo: string, target: string, on: boolean): { form: TeamForm; confirm?: string } {
	const projects = f.projects.map((p) => {
		if (p.repo !== repo) return p;
		const rest = p.allow.filter((a) => a !== target);
		return { ...p, allow: on ? [...rest, target] : rest };
	});
	const confirm = on && target === 'merge-release' ? 'merge-release menggabungkan ke branch rilis tanpa kamu. Izinkan?' : undefined;
	return { form: { ...f, projects }, confirm };
}

/** Copies the preset numbers; personas, dirs and projects stay as they are. */
export function applyPreset(f: TeamForm, p: PresetValues): TeamForm {
	return {
		...f,
		limits: limitsOf(p.assistantLimits),
		total: String(p.totalAssistants),
		teams: String(p.teamLimit),
		heavy: String(p.heavySlots),
		browser: String(p.browserSlots),
		manualSeniors: p.manualSeniors
	};
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function presetLabel(v: TeamSettingsView): string {
	const suggested = `disarankan ${cap(v.suggested)}`;
	if (v.totalMb === null || v.nominalGb === null) return `RAM tidak terbaca · ${suggested}`;
	const gb = (v.totalMb / 1024).toFixed(1).replace('.', ',');
	return `RAM terbaca ${gb} GB (kelas ${v.nominalGb} GB) · ${suggested}`;
}

/**
 * One summary line per dir (persona files only; the hook file is not counted), then one line
 * per failed item. `labels` maps a dir path to its short name (default: the path).
 */
export function reportLines(r: InstallReport, labels: Record<string, string> = {}): string[] {
	const dirs: string[] = [];
	for (const i of r.items) if (!dirs.includes(i.dir)) dirs.push(i.dir);
	const lines: string[] = [];
	for (const dir of dirs) {
		const items = r.items.filter((i) => i.dir === dir);
		const agents = items.filter((i) => i.file.endsWith('.md'));
		const n = (a: string) => agents.filter((i) => i.action === a).length;
		const mcp = items.find((i) => i.file === 'mcp');
		let line = `${labels[dir] ?? dir}: ${n('written')} ditulis, ${n('removed')} dihapus, ${n('foreign')} milik user`;
		if (mcp) line += mcp.action === 'failed' ? ', MCP gagal' : ', MCP ok';
		lines.push(line);
	}
	for (const i of r.items) {
		if (i.action === 'failed') lines.push(`${i.dir}/${i.file}: ${i.message ?? 'gagal'}`);
	}
	return lines;
}

/** Orchestrator first, then each senior followed by its assistants (indented). */
export function personaRows(v: TeamSettingsView): (PersonaRow & { indent: boolean })[] {
	const out: (PersonaRow & { indent: boolean })[] = [];
	for (const p of v.personas.filter((x) => x.role === 'orchestrator')) out.push({ ...p, indent: false });
	for (const s of v.personas.filter((x) => x.role === 'senior')) {
		out.push({ ...s, indent: false });
		for (const a of v.personas.filter((x) => x.role === 'assistant' && x.senior === s.id)) out.push({ ...a, indent: true });
	}
	return out;
}
