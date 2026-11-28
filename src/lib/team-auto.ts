import type { ApprovalEntry, AutoRun, ItemState, ScopeKind, ScopeReq, TeamKind } from './api';

export type ScopeForm = { kind: ScopeKind; source: string; qaCheckMin: string };

/** Same checks and messages as the backend, so a bad scope is caught before the call. */
export function scopeFromForm(
	f: ScopeForm,
	teamKind: TeamKind,
	epicKey = ''
): { ok: true; scope: ScopeReq } | { ok: false; error: string } {
	let source = f.source.trim();
	if (source === '' && f.kind === 'epic') source = epicKey.trim();
	if (source === '') return { ok: false, error: 'Lingkup wajib diisi' };
	if (f.kind === 'epic' && teamKind === 'bugfix') return { ok: false, error: 'Lingkup epic hanya untuk tim epic' };
	const t = f.qaCheckMin.trim();
	const min = t === '' ? 30 : /^\d+$/.test(t) ? Number(t) : NaN;
	if (!(min >= 5 && min <= 240)) return { ok: false, error: 'Interval cek QA 5 sampai 240 menit' };
	if (f.kind === 'plans' && f.source.split('\n').filter((l) => l.trim() !== '').length > 50) return { ok: false, error: 'Maks 50 plan' };
	return { ok: true, scope: { kind: f.kind, source, qaCheckMin: min } };
}

/** Same texts as the backend `allow_warnings`. */
export function allowWarnings(allow: string[], kind: ScopeKind): string[] {
	const has = (t: string) => allow.includes(t);
	const out: string[] = [];
	if (has('merge-release')) out.push('merge-release menggabungkan ke branch rilis tanpa kamu');
	if ((kind === 'epic' || kind === 'query') && !['merge-shared', 'tracker-transition', 'tracker-comment'].every(has)) {
		out.push('Serah terima ke QA perusahaan akan berhenti di daftar approval (izinkan merge-shared, tracker-transition, tracker-comment)');
	}
	return out;
}

export type ApprovalGroup = { session: string; team: string; entries: ApprovalEntry[] };

/** Grouped by session then team (stable), entries oldest first. */
export function groupApprovals(list: ApprovalEntry[]): ApprovalGroup[] {
	const groups: ApprovalGroup[] = [];
	for (const e of list) {
		let g = groups.find((x) => x.session === e.session && x.team === e.team);
		if (!g) groups.push((g = { session: e.session, team: e.team, entries: [] }));
		g.entries.push(e);
	}
	for (const g of groups) g.entries.sort((a, b) => a.createdMs - b.createdMs);
	return groups.sort((a, b) => a.team.localeCompare(b.team) || a.session.localeCompare(b.session));
}

export function approvalLine(e: ApprovalEntry): string {
	if (e.kind === 'decision') return `Butuh keputusan · ${e.item ?? ''} — ${e.summary}`;
	if (e.kind === 'makefileChanged') return 'Makefile tim berubah — setujui untuk memakai isi baru';
	return `${e.persona} · ${[e.target ?? '', ...e.args].filter((x) => x !== '').join(' ')} — ${e.summary}`;
}

/** Entries "Setujui semua" may answer; a Makefile change is read and approved on its own. */
export const bulkApprovable = (entries: ApprovalEntry[]): ApprovalEntry[] => entries.filter((e) => e.kind === 'action');

export function itemCounts(run: AutoRun | null): Record<ItemState, number> {
	const c: Record<ItemState, number> = { antre: 0, kerja: 0, nunggu_qa: 0, selesai: 0, buntu: 0 };
	for (const i of run?.items ?? []) c[i.state] += 1;
	return c;
}
