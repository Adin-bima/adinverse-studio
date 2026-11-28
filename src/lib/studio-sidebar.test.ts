import { describe, expect, it } from 'vitest';
import type { AutoRun, GateUsageView, Member, Team } from './api';
import type { AgentStatus, Pane, SessionView } from './types';
import {
	STUDIO_FILTERS,
	autoBadge,
	filterStudio,
	formatAge,
	memberRow,
	metaLine,
	orderMembers,
	studioGroups
} from './studio-sidebar';

const NOW = 10_000_000;
const MIN = 60_000;
const LABELS = { orchestrator: 'Orchestrator', 'senior-fe': 'Senior FE', 'senior-qa': 'Senior QA' };

function member(over: Partial<Member>): Member {
	return {
		pane: 'w1:p1',
		workspaceId: 'w1',
		persona: 'orchestrator',
		role: 'orchestrator',
		field: null,
		parent: null,
		taskId: null,
		title: null,
		currentTask: null,
		cwd: '/tmp/toko',
		branch: null,
		state: 'working',
		leaseIds: [],
		createdMs: NOW - 60 * MIN,
		reportedMs: null,
		reportPath: null,
		...over
	};
}

function mkTeam(over: Partial<Team> = {}): Team {
	return {
		name: 'epic-toko',
		kind: 'epic',
		mode: 'manual',
		session: 'kerja',
		workspaceId: 'w1',
		cwd: '/tmp/toko',
		repo: null,
		configDir: null,
		resultsDir: '/tmp/toko/hasil',
		createdMs: 1,
		nextTask: 3,
		closed: false,
		members: [
			member({ pane: 'w1:p1', createdMs: 1 }),
			member({ pane: 'w1:p3', persona: 'senior-qa', role: 'senior', createdMs: 3 }),
			member({ pane: 'w1:p2', persona: 'senior-fe', role: 'senior', createdMs: 2 }),
			member({
				pane: 'w3:p1',
				workspaceId: 'w3',
				persona: 'asisten-fe',
				role: 'assistant',
				parent: 'w1:p2',
				taskId: 'fe-2',
				state: 'review',
				createdMs: 6,
				reportedMs: NOW - 12 * MIN
			}),
			member({
				pane: 'w2:p1',
				workspaceId: 'w2',
				persona: 'asisten-fe',
				role: 'assistant',
				parent: 'w1:p2',
				taskId: 'fe-1',
				state: 'working',
				createdMs: 5
			}),
			member({
				pane: 'w4:p1',
				workspaceId: 'w4',
				persona: 'asisten-qa',
				role: 'assistant',
				parent: 'w1:p3',
				taskId: 'qa-1',
				state: 'retired',
				createdMs: 7
			})
		],
		...over
	};
}

function pane(id: string, status: AgentStatus, over: Partial<Pane> = {}): Pane {
	return {
		id,
		tabId: 't',
		workspaceId: id.split(':')[0],
		agent: 'claude',
		agentStatus: status,
		title: null,
		label: null,
		focused: false,
		cwd: null,
		stateChangeSeq: 0,
		...over
	};
}

function mkView(panes: Pane[]): SessionView {
	return {
		name: 'kerja',
		version: null,
		protocol: 1,
		workspaces: [],
		tabs: [],
		panes,
		focusedWorkspaceId: null,
		focusedTabId: null,
		focusedPaneId: null,
		layoutArea: null,
		layout: null
	};
}

const VIEW = mkView([
	pane('w1:p1', 'idle'),
	pane('w1:p2', 'idle'),
	pane('w1:p3', 'idle'),
	pane('w2:p1', 'working'),
	pane('w3:p1', 'idle')
]);

const EMPTY: GateUsageView = { gates: [], holders: [], leases: [], waiters: [], pools: [] };

function waiter(gate: string, pane: string, position = 1, session = 'kerja') {
	return { gate, holder: { session, pane }, position, sinceMs: NOW };
}

const byPane = (t: Team, p: string) => t.members.find((m) => m.pane === p)!;

describe('orderMembers', () => {
	it('orders_tree', () => {
		expect(orderMembers(mkTeam()).map((m) => m.pane)).toEqual(['w1:p1', 'w1:p2', 'w2:p1', 'w3:p1', 'w1:p3']);
	});

	it('puts orphan assistants last', () => {
		const t = mkTeam();
		t.members.push(member({ pane: 'w9:p1', role: 'assistant', persona: 'asisten-fe', parent: 'gone', createdMs: 2 }));
		expect(orderMembers(t).map((m) => m.pane).at(-1)).toBe('w9:p1');
	});
});

describe('studioGroups', () => {
	it('retired_hidden', () => {
		const [g] = studioGroups([mkTeam()], 'kerja', VIEW, EMPTY, LABELS, NOW);
		expect(g.rows.map((r) => r.taskId)).not.toContain('qa-1');
		expect(g.rows).toHaveLength(5);
	});

	it('groups_for_session_only', () => {
		const teams = [
			mkTeam(),
			mkTeam({ name: 'epic-lain', session: 'lain' }),
			mkTeam({ name: 'epic-tutup', closed: true })
		];
		const gs = studioGroups(teams, 'kerja', VIEW, EMPTY, LABELS, NOW);
		expect(gs.map((g) => g.key)).toEqual(['team:epic-toko']);
		expect(gs[0].session).toBe('kerja');
		expect(studioGroups(teams, null, VIEW, EMPTY, LABELS, NOW)).toEqual([]);
	});

	it('auto_badge_states', () => {
		expect(autoBadge(mkTeam())).toBeNull();
		expect(autoBadge(mkTeam({ mode: 'fullAuto' }))).toBe('AUTO');
		expect(autoBadge(mkTeam({ mode: 'fullAuto', paused: true }))).toBe('AUTO · jeda');
		const run = { finished: true } as unknown as AutoRun;
		expect(autoBadge(mkTeam({ mode: 'fullAuto', auto: run }))).toBe('AUTO · selesai');
		expect(autoBadge(mkTeam({ mode: 'fullAuto', paused: true, auto: run }))).toBe('AUTO · selesai');
		expect(autoBadge(mkTeam({ mode: 'manual', paused: true }))).toBeNull();
	});

	it('auto_badge', () => {
		expect(autoBadge(mkTeam())).toBeNull();
		const [m] = studioGroups([mkTeam()], 'kerja', VIEW, EMPTY, LABELS, NOW);
		expect(m.auto).toBeNull();
		expect(m.rows.every((r) => !r.auto)).toBe(true);
		const auto = mkTeam({ mode: 'fullAuto' });
		expect(autoBadge(auto)).toBe('AUTO');
		const [a] = studioGroups([auto], 'kerja', VIEW, EMPTY, LABELS, NOW);
		expect(a.auto).toBe('AUTO');
		expect(a.rows.every((r) => r.auto)).toBe(true);
	});
});

describe('memberRow', () => {
	it('badges_follow_precedence', () => {
		const t = mkTeam();
		const blocked = mkView([pane('w2:p1', 'blocked')]);
		const w = (state: Member['state']) => ({ ...byPane(t, 'w2:p1'), state });
		const row = (m: Member, v: SessionView | null, u: GateUsageView | null = EMPTY) =>
			memberRow(m, t, v, u, LABELS, NOW);
		expect(row(w('failed'), blocked).badge).toBe('gagal');
		expect(row(w('working'), blocked).badge).toBe('butuh kamu');
		const queued = { ...EMPTY, waiters: [waiter('heavy', 'w2:p1')] };
		expect(row(w('working'), VIEW, queued).badge).toBe('antre');
		expect(row(w('revision'), VIEW).badge).toBe('revisi');
		expect(row(w('review'), VIEW).badge).toBe('review');
		expect(row(w('starting'), VIEW).badge).toBe('mulai');
		expect(row(w('working'), VIEW).badge).toBeNull();
	});

	it('starting_member_without_pane', () => {
		const t = mkTeam();
		const m = { ...byPane(t, 'w2:p1'), state: 'starting' as const };
		const r = memberRow(m, t, mkView([]), EMPTY, LABELS, NOW);
		expect(r.marker.kind).toBe('none');
		expect(r.badge).toBe('mulai');
		expect(memberRow(m, t, null, null, LABELS, NOW).marker.kind).toBe('none');
	});

	it('desc_fallbacks', () => {
		const t = mkTeam();
		const fe1 = { ...byPane(t, 'w2:p1'), currentTask: 'fe-1 · form' };
		expect(memberRow(fe1, t, VIEW, EMPTY, LABELS, NOW).desc).toBe('fe-1 · form');
		const fe2 = { ...byPane(t, 'w3:p1'), title: 'Halaman keranjang' };
		expect(memberRow(fe2, t, VIEW, EMPTY, LABELS, NOW).desc).toBe('Halaman keranjang');
		expect(memberRow(byPane(t, 'w1:p1'), t, VIEW, EMPTY, LABELS, NOW).desc).toBe('Agent diam');
	});

	it('names', () => {
		const t = mkTeam();
		const row = (p: string, labels = LABELS) => memberRow(byPane(t, p), t, VIEW, EMPTY, labels, NOW);
		expect(row('w2:p1').name).toBe('fe-1');
		expect(row('w1:p2').name).toBe('Senior FE');
		expect(row('w1:p2', {}).name).toBe('senior-fe');
		expect(row('w2:p1').nested).toBe(true);
		expect(row('w1:p2').nested).toBe(false);
	});

	it('kind follows pane and waiters', () => {
		const t = mkTeam();
		const queued = { ...EMPTY, waiters: [waiter('heavy', 'w2:p1')] };
		expect(memberRow(byPane(t, 'w2:p1'), t, VIEW, EMPTY, LABELS, NOW).kind).toBe('working');
		expect(memberRow(byPane(t, 'w2:p1'), t, VIEW, queued, LABELS, NOW).kind).toBe('queued');
		expect(memberRow(byPane(t, 'w1:p1'), t, VIEW, EMPTY, LABELS, NOW).kind).toBe('other');
		const b = mkView([pane('w1:p1', 'blocked')]);
		expect(memberRow(byPane(t, 'w1:p1'), t, b, queued, LABELS, NOW).kind).toBe('blocked');
	});
});

describe('metaLine', () => {
	it('meta_line_parts', () => {
		const t = mkTeam();
		const fe1 = byPane(t, 'w2:p1');
		const usage: GateUsageView = {
			gates: [],
			holders: [
				{ gate: 'heavy', slot: 0, holder: null, session: 'kerja', pane: 'w2:p1' },
				{ gate: 'heavy', slot: 1, holder: null, session: 'lain', pane: 'w2:p1' }
			],
			leases: [
				{ id: 'a', holder: { session: 'kerja', pane: 'w2:p1' }, acquiredMs: 0, expiresMs: 1, kind: 'slot', gate: 'browser', slot: 2 },
				{ id: 'b', holder: { session: 'kerja', pane: 'w2:p1' }, acquiredMs: 0, expiresMs: 1, kind: 'accounts', accounts: { admin: 'ADMIN3' } },
				{ id: 'c', holder: { session: 'kerja', pane: 'w2:p1' }, acquiredMs: 0, expiresMs: 1, kind: 'slot', gate: 'assistant:fe', slot: 0 },
				{ id: 'd', holder: { session: 'lain', pane: 'w2:p1' }, acquiredMs: 0, expiresMs: 1, kind: 'slot', gate: 'docker', slot: 0 }
			],
			waiters: [],
			pools: []
		};
		expect(metaLine({ ...fe1, createdMs: NOW - 6 * MIN }, usage, 'kerja', NOW)).toBe('browser · heavy · ADMIN3 · 6m');
		expect(metaLine(byPane(t, 'w3:p1'), EMPTY, 'kerja', NOW)).toBe('laporan siap · 12m');
		const senior = byPane(t, 'w1:p2');
		const q = { ...EMPTY, waiters: [waiter('heavy', 'w1:p2', 1)] };
		expect(metaLine(senior, q, 'kerja', NOW)).toBe('antre heavy #1');
		expect(metaLine(senior, null, 'kerja', NOW)).toBe('');
	});
});

describe('formatAge', () => {
	it('format_age', () => {
		expect(formatAge(59_999)).toBe('<1m');
		expect(formatAge(12 * MIN)).toBe('12m');
		expect(formatAge(65 * MIN)).toBe('1j 5m');
	});
});

describe('filterStudio', () => {
	const t = mkTeam();
	const rowsOf = (gs: ReturnType<typeof filterStudio>) => gs.flatMap((g) => g.rows.map((r) => r.name));

	it('filter_and_search', () => {
		const usage = { ...EMPTY, waiters: [waiter('heavy', 'w2:p1')] };
		const gs = studioGroups([t], 'kerja', VIEW, usage, LABELS, NOW);
		expect(rowsOf(filterStudio(gs, '', 'queued'))).toEqual(['Senior FE', 'fe-1']);
		expect(filterStudio(gs, '', 'blocked')).toEqual([]);
		expect(rowsOf(filterStudio(gs, 'TOKO', 'all'))).toHaveLength(5);

		const withDesc = mkTeam();
		byPane(withDesc, 'w2:p1').currentTask = 'fe-1 · form';
		const g2 = studioGroups([withDesc], 'kerja', VIEW, EMPTY, LABELS, NOW);
		expect(rowsOf(filterStudio(g2, 'form', 'all'))).toEqual(['Senior FE', 'fe-1']);
		expect(rowsOf(filterStudio(g2, 'fe-2', 'all'))).toEqual(['Senior FE', 'fe-2']);
		expect(filterStudio(g2, '', 'all')).toBe(g2);
	});

	it('exposes the four filters', () => {
		expect(STUDIO_FILTERS.map((f) => f.label)).toEqual(['Semua', 'Butuh kamu', 'Jalan', 'Antre']);
	});
});
