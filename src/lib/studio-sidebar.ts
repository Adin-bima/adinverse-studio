import type { GateUsageView, Member, Team } from './api';
import { statusMarker, type Marker } from './sidebar';
import type { AgentStatus, SessionView } from './types';

export type StudioBadge = 'gagal' | 'butuh kamu' | 'antre' | 'revisi' | 'review' | 'mulai';
export type StudioKind = 'blocked' | 'working' | 'queued' | 'other';

export type StudioRow = {
	pane: string;
	workspaceId: string;
	name: string;
	persona: string;
	taskId: string | null;
	nested: boolean;
	marker: Marker;
	badge: StudioBadge | null;
	desc: string;
	meta: string;
	auto: boolean;
	kind: StudioKind;
};

export type StudioGroup = {
	/** `team:<name>`, the key in `collapsed`. */
	key: string;
	name: string;
	session: string;
	auto: string | null;
	rows: StudioRow[];
};

export type StudioFilter = 'all' | 'blocked' | 'working' | 'queued';

export const STUDIO_FILTERS: { id: StudioFilter; label: string }[] = [
	{ id: 'all', label: 'Semua' },
	{ id: 'blocked', label: 'Butuh kamu' },
	{ id: 'working', label: 'Jalan' },
	{ id: 'queued', label: 'Antre' }
];

export function autoBadge(team: Team): 'AUTO' | 'AUTO · jeda' | 'AUTO · selesai' | null {
	if (team.mode !== 'fullAuto') return null;
	if (team.auto?.finished) return 'AUTO · selesai';
	return team.paused ? 'AUTO · jeda' : 'AUTO';
}

/** Orchestrator, then each senior followed by its assistants; orphan assistants last. */
export function orderMembers(team: Team): Member[] {
	const live = team.members.filter((m) => m.state !== 'retired');
	const byAge = (a: Member, b: Member) => a.createdMs - b.createdMs;
	const seniors = live.filter((m) => m.role === 'senior').sort(byAge);
	const out: Member[] = live.filter((m) => m.role === 'orchestrator').sort(byAge);
	const placed = new Set<Member>();
	for (const s of seniors) {
		out.push(s);
		for (const a of live.filter((m) => m.role === 'assistant' && m.parent === s.pane).sort(byAge)) {
			out.push(a);
			placed.add(a);
		}
	}
	for (const a of live.filter((m) => m.role === 'assistant' && !placed.has(m)).sort(byAge)) out.push(a);
	return out;
}

export function formatAge(ms: number): string {
	if (ms < 60_000) return '<1m';
	if (ms < 3_600_000) return `${Math.floor(ms / 60_000)}m`;
	const h = Math.floor(ms / 3_600_000);
	const m = Math.floor((ms % 3_600_000) / 60_000);
	return `${h}j ${m}m`;
}

const isAssistantGate = (gate: string) => gate.startsWith('assistant:');

function waitsOf(m: Member, usage: GateUsageView | null, session: string) {
	return (usage?.waiters ?? []).filter((w) => w.holder?.pane === m.pane && w.holder.session === session);
}

export function metaLine(m: Member, usage: GateUsageView | null, session: string, nowMs: number): string {
	const parts: string[] = [];
	if (usage) {
		const gates = new Set<string>();
		const accounts: string[] = [];
		for (const l of usage.leases) {
			if (l.holder.pane !== m.pane || l.holder.session !== session) continue;
			if (l.kind === 'slot') {
				if (!isAssistantGate(l.gate)) gates.add(l.gate);
			} else {
				accounts.push(...Object.values(l.accounts));
			}
		}
		for (const h of usage.holders) {
			if (h.pane === m.pane && h.session === session && !isAssistantGate(h.gate)) gates.add(h.gate);
		}
		parts.push(...[...gates].sort(), ...accounts.sort());
		for (const w of waitsOf(m, usage, session)) parts.push(`antre ${w.gate} #${w.position}`);
	}
	if (m.role === 'assistant') {
		if (m.state === 'review' && m.reportedMs != null) {
			parts.push(`laporan siap · ${formatAge(nowMs - m.reportedMs)}`);
		} else {
			parts.push(formatAge(nowMs - m.createdMs));
		}
	}
	return parts.join(' · ');
}

export function memberRow(
	m: Member,
	team: Team,
	view: SessionView | null,
	usage: GateUsageView | null,
	labels: Record<string, string>,
	nowMs: number
): StudioRow {
	const pane = view?.panes.find((p) => p.id === m.pane);
	const status: AgentStatus | null = pane ? pane.agentStatus : null;
	const marker = statusMarker(status);
	const waiting = waitsOf(m, usage, team.session).length > 0;
	const blocked = status === 'blocked';

	let badge: StudioBadge | null = null;
	if (m.state === 'failed') badge = 'gagal';
	else if (blocked) badge = 'butuh kamu';
	else if (waiting) badge = 'antre';
	else if (m.state === 'revision') badge = 'revisi';
	else if (m.state === 'review') badge = 'review';
	else if (m.state === 'starting') badge = 'mulai';

	const label = labels[m.persona] ?? m.persona;
	const nested = m.role === 'assistant';
	return {
		pane: m.pane,
		workspaceId: m.workspaceId,
		name: nested ? (m.taskId ?? label) : label,
		persona: m.persona,
		taskId: m.taskId,
		nested,
		marker,
		badge,
		desc: m.currentTask ?? m.title ?? marker.text,
		meta: metaLine(m, usage, team.session, nowMs),
		auto: autoBadge(team) !== null,
		kind: blocked ? 'blocked' : waiting ? 'queued' : status === 'working' ? 'working' : 'other'
	};
}

export function studioGroups(
	teams: Team[],
	session: string | null,
	view: SessionView | null,
	usage: GateUsageView | null,
	labels: Record<string, string>,
	nowMs: number
): StudioGroup[] {
	return teams
		.filter((t) => t.session === session && !t.closed)
		.sort((a, b) => a.createdMs - b.createdMs)
		.map((t) => ({
			key: `team:${t.name}`,
			name: t.name,
			session: t.session,
			auto: autoBadge(t),
			rows: orderMembers(t).map((m) => memberRow(m, t, view, usage, labels, nowMs))
		}));
}

const haystack = (r: StudioRow) =>
	[r.name, r.persona, r.taskId ?? '', r.desc].join('\n').toLowerCase();

/** A senior stays when one of its assistants matches (tree context); empty groups drop out. */
export function filterStudio(groups: StudioGroup[], query: string, f: StudioFilter): StudioGroup[] {
	const q = query.trim().toLowerCase();
	if (!q && f === 'all') return groups;
	const out: StudioGroup[] = [];
	for (const g of groups) {
		const teamHit = q !== '' && g.name.toLowerCase().includes(q);
		const hits = g.rows.map((r) => (f === 'all' || r.kind === f) && (!q || teamHit || haystack(r).includes(q)));
		const keep = g.rows.map((r, i) => hits[i]);
		g.rows.forEach((r, i) => {
			if (!r.nested || !hits[i]) return;
			for (let j = i - 1; j >= 0; j--) {
				if (!g.rows[j].nested) {
					keep[j] = true;
					break;
				}
			}
		});
		const rows = g.rows.filter((_, i) => keep[i]);
		if (rows.length) out.push({ ...g, rows });
	}
	return out;
}
