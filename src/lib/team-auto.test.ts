import { describe, expect, it } from 'vitest';
import type { ApprovalEntry, AutoRun, ScopeItem } from './api';
import { allowWarnings, approvalLine, bulkApprovable, groupApprovals, itemCounts, scopeFromForm } from './team-auto';

describe('scopeFromForm', () => {
	it('rejects_bad_scopes', () => {
		const many = Array.from({ length: 51 }, (_, i) => `p${i}.md`).join('\n');
		expect(scopeFromForm({ kind: 'plans', source: many, qaCheckMin: '30' }, 'epic')).toEqual({ ok: false, error: 'Maks 50 plan' });
		expect(scopeFromForm({ kind: 'epic', source: 'X-1', qaCheckMin: '30' }, 'bugfix')).toEqual({
			ok: false,
			error: 'Lingkup epic hanya untuk tim epic'
		});
		expect(scopeFromForm({ kind: 'epic', source: 'X-1', qaCheckMin: '30' }, 'bebas')).toEqual({
			ok: false,
			error: 'Lingkup epic hanya untuk tim epic'
		});
		expect(scopeFromForm({ kind: 'plans', source: 'a.md', qaCheckMin: '30' }, 'bebas').ok).toBe(true);
		expect(scopeFromForm({ kind: 'query', source: 'q', qaCheckMin: '30' }, 'bebas').ok).toBe(true);
		expect(scopeFromForm({ kind: 'query', source: 'q', qaCheckMin: '4' }, 'epic')).toEqual({
			ok: false,
			error: 'Interval cek QA 5 sampai 240 menit'
		});
		expect(scopeFromForm({ kind: 'query', source: '  ', qaCheckMin: '30' }, 'epic')).toEqual({ ok: false, error: 'Lingkup wajib diisi' });
	});

	it('accepts_and_defaults_epic', () => {
		expect(scopeFromForm({ kind: 'query', source: ' q ', qaCheckMin: '45' }, 'epic')).toEqual({
			ok: true,
			scope: { kind: 'query', source: 'q', qaCheckMin: 45 }
		});
		const r = scopeFromForm({ kind: 'epic', source: '', qaCheckMin: '30' }, 'epic', 'EP-7');
		expect(r).toEqual({ ok: true, scope: { kind: 'epic', source: 'EP-7', qaCheckMin: 30 } });
		expect(scopeFromForm({ kind: 'epic', source: '', qaCheckMin: '30' }, 'epic').ok).toBe(false);
	});
});

describe('allowWarnings', () => {
	it('cases', () => {
		expect(allowWarnings(['push'], 'query').some((w) => w.includes('Serah terima ke QA perusahaan'))).toBe(true);
		expect(allowWarnings(['merge-release'], 'plans')).toEqual(['merge-release menggabungkan ke branch rilis tanpa kamu']);
		expect(allowWarnings([], 'plans')).toEqual([]);
		expect(allowWarnings(['merge-shared', 'tracker-transition', 'tracker-comment'], 'epic')).toEqual([]);
	});
});

const ap = (over: Partial<ApprovalEntry>): ApprovalEntry => ({
	id: 'a',
	session: 's1',
	team: 'epic-a',
	pane: 'w:1',
	persona: 'Senior FE',
	kind: 'action',
	target: 'push',
	args: [],
	summary: 'kirim',
	item: null,
	createdMs: 1,
	...over
});

describe('approvals', () => {
	it('groups_stable', () => {
		const g = groupApprovals([
			ap({ id: '1', team: 'b', createdMs: 5 }),
			ap({ id: '2', team: 'a', createdMs: 9 }),
			ap({ id: '3', team: 'b', createdMs: 2 }),
			ap({ id: '4', team: 'a', createdMs: 1 })
		]);
		expect(g.map((x) => [x.team, x.entries.map((e) => e.id)])).toEqual([
			['a', ['4', '2']],
			['b', ['3', '1']]
		]);
		expect(groupApprovals([ap({ session: 's2', team: 'a' }), ap({ session: 's1', team: 'a' })]).map((x) => x.session)).toEqual(['s1', 's2']);
	});

	it('lines', () => {
		expect(approvalLine(ap({ args: ['a', 'b'] }))).toBe('Senior FE · push a b — kirim');
		expect(approvalLine(ap({ args: [] }))).toBe('Senior FE · push — kirim');
		expect(approvalLine(ap({ kind: 'decision', item: 'plan-2', summary: 'pilih A atau B' }))).toBe('Butuh keputusan · plan-2 — pilih A atau B');
		expect(approvalLine(ap({ kind: 'makefileChanged' }))).toBe('Makefile tim berubah — setujui untuk memakai isi baru');
	});
});

describe('bulkApprovable', () => {
	it('leaves_makefile_change_and_decision_out', () => {
		const list = [ap({ id: '1' }), ap({ id: '2', kind: 'makefileChanged' }), ap({ id: '3', kind: 'decision' })];
		expect(bulkApprovable(list).map((e) => e.id)).toEqual(['1']);
		expect(bulkApprovable([ap({ id: '2', kind: 'makefileChanged' })])).toEqual([]);
	});
});

describe('itemCounts', () => {
	const item = (state: ScopeItem['state']): ScopeItem => ({ id: 'x', title: 't', state, note: null, commit: null, pr: null, qa: null, updatedMs: 0 });
	it('counts', () => {
		expect(itemCounts(null)).toEqual({ antre: 0, kerja: 0, nunggu_qa: 0, selesai: 0, buntu: 0 });
		const run = { items: [item('antre'), item('selesai'), item('selesai'), item('buntu')] } as unknown as AutoRun;
		expect(itemCounts(run)).toEqual({ antre: 1, kerja: 0, nunggu_qa: 0, selesai: 2, buntu: 1 });
	});
});
