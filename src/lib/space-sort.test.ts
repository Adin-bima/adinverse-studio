import { describe, expect, test } from 'vitest';
import { groupSpaces } from './grouping';
import {
	groupSortOf,
	noteActivity,
	parseGroupSort,
	parseSortMode,
	SORT_MODES,
	sortGroup,
	sortSpaces,
	withGroupSort,
	type SortContext
} from './space-sort';
import type { AgentStatus, SessionView, Workspace } from './types';

const ws = (id: string, label: string, agentStatus: AgentStatus = 'idle', repo?: { linked: boolean }): Workspace => ({
	id,
	number: 1,
	label,
	agentStatus,
	activeTabId: 't',
	focused: false,
	worktree: repo
		? { checkoutPath: `/r/${label}`, isLinkedWorktree: repo.linked, repoKey: 'rk', repoName: 'repo', repoRoot: '/r' }
		: null
});
const ctx = (p: Partial<SortContext> = {}): SortContext => ({ activity: {}, unseen: new Set(), ...p });
const ids = (l: Workspace[]) => l.map((w) => w.id);

describe('modes', () => {
	test('labels in menu order', () => {
		expect(SORT_MODES.map((m) => m.label)).toEqual(['Urutan herdr', 'Nama A–Z', 'Aktivitas terakhir', 'Status']);
	});
	test('herdr keeps the same array', () => {
		const l = [ws('1', 'b'), ws('2', 'a')];
		expect(sortSpaces(l, 'herdr', ctx())).toBe(l);
	});
	test('name: case-insensitive, numeric, stable ties', () => {
		const l = [ws('1', 'x10'), ws('2', 'B'), ws('3', 'x9'), ws('4', 'a'), ws('5', 'b')];
		expect(ids(sortSpaces(l, 'name', ctx()))).toEqual(['4', '2', '5', '3', '1']);
	});
	test('activity: most recent first, unknown last in herdr order', () => {
		const l = [ws('1', 'a'), ws('2', 'b'), ws('3', 'c'), ws('4', 'd')];
		const r = sortSpaces(l, 'activity', ctx({ activity: { '3': 50, '2': 90 } }));
		expect(ids(r)).toEqual(['2', '3', '1', '4']);
	});
	test('status: blocked, working, done unseen, rest; ties stable', () => {
		const l = [
			ws('1', 'a', 'idle'),
			ws('2', 'b', 'done'),
			ws('3', 'c', 'working'),
			ws('4', 'd', 'blocked'),
			ws('5', 'e', 'working'),
			ws('6', 'f', 'done')
		];
		const r = sortSpaces(l, 'status', ctx({ unseen: new Set(['6']) }));
		expect(ids(r)).toEqual(['4', '3', '5', '6', '1', '2']);
	});
});

describe('sortGroup', () => {
	test('main checkout stays first in a repo group', () => {
		const [g] = groupSpaces([
			ws('m', 'zz-main', 'idle', { linked: false }),
			ws('w1', 'c', 'idle', { linked: true }),
			ws('w2', 'a', 'idle', { linked: true })
		]);
		const s = sortGroup(g, 'name', ctx());
		expect(s.main?.id).toBe('m');
		expect(ids(s.worktrees)).toEqual(['w2', 'w1']);
		expect(sortGroup(g, 'herdr', ctx())).toBe(g);
	});
});

describe('persisted group sort', () => {
	test('lenient parse drops bad entries and "herdr"', () => {
		expect(parseGroupSort(null)).toEqual({});
		expect(parseGroupSort([1])).toEqual({});
		expect(
			parseGroupSort({ s: { rk: 'name', '': 'status', x: 'bogus', y: 'herdr', z: 3 }, t: 'no', u: {} })
		).toEqual({ s: { rk: 'name', '': 'status' } });
		expect(parseSortMode('activity')).toBe('activity');
		expect(parseSortMode(undefined)).toBe('herdr');
	});
	test('set / get per session and group', () => {
		let m = withGroupSort({}, 's', 'rk', 'name');
		expect(groupSortOf(m, 's', 'rk')).toBe('name');
		expect(groupSortOf(m, 's', '')).toBe('herdr');
		expect(groupSortOf(m, 't', 'rk')).toBe('herdr');
		m = withGroupSort(m, 's', 'rk', 'herdr');
		expect(m).toEqual({});
	});
});

describe('noteActivity', () => {
	const view = (list: Workspace[], focused: string | null) =>
		({ workspaces: list, focusedWorkspaceId: focused }) as unknown as SessionView;
	test('status changes and new focus are stamped; nothing new = same object', () => {
		const a = view([ws('1', 'a'), ws('2', 'b')], '1');
		const first = noteActivity({}, undefined, a, 10);
		expect(first).toEqual({ '1': 10 });
		expect(noteActivity(first, a, a, 20)).toBe(first);
		const b = view([ws('1', 'a'), ws('2', 'b', 'working')], '1');
		expect(noteActivity(first, a, b, 30)).toEqual({ '1': 10, '2': 30 });
		const c = view([ws('1', 'a'), ws('2', 'b')], '2');
		expect(noteActivity(first, a, c, 40)).toEqual({ '1': 10, '2': 40 });
	});
	test('closed spaces are dropped from the map', () => {
		const a = view([ws('1', 'a'), ws('2', 'b')], '1');
		const prev = { '1': 10, '2': 20, '9': 5 };
		const out = noteActivity(prev, a, a, 50);
		expect(out).toEqual({ '1': 10, '2': 20 });
		expect(prev).toEqual({ '1': 10, '2': 20, '9': 5 });
	});
});
