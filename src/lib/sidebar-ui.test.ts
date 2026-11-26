import { describe, expect, it } from 'vitest';
import type { AgentRow } from './agents';
import { groupSpaces } from './grouping';
import {
	activeSpaceCwd,
	clampWidth,
	filterByStatus,
	nextBlockedAgent,
	spaceFolder,
	spaceName,
	statusMarker,
	tabStatus
} from './sidebar';
import type { AgentStatus, Pane, SessionView, Workspace } from './types';

const ws = (id: string, status: AgentStatus, linked: boolean | null, label = id): Workspace => ({
	id,
	number: 1,
	label,
	agentStatus: status,
	activeTabId: `${id}:t1`,
	focused: false,
	worktree:
		linked === null
			? null
			: {
					checkoutPath: `/repo/wt/${id}-dir/`,
					isLinkedWorktree: linked,
					repoKey: 'k',
					repoName: 'repo',
					repoRoot: '/repo'
				}
});

const pane = (over: Partial<Pane>): Pane => ({
	id: 'p',
	tabId: 't',
	workspaceId: 'w',
	agent: null,
	agentStatus: 'unknown',
	title: null,
	focused: false,
	cwd: null,
	label: null,
	stateChangeSeq: 0,
	...over
});

const row = (session: string, paneId: string): AgentRow => ({
	session,
	paneId,
	workspaceId: 'w',
	description: '',
	spaceName: ''
});

describe('statusMarker', () => {
	it('maps every status to a marker and words', () => {
		expect(statusMarker('working')).toEqual({ kind: 'working', text: 'Agent bekerja' });
		expect(statusMarker('blocked')).toEqual({ kind: 'blocked', text: 'Menunggu kamu' });
		expect(statusMarker('idle')).toEqual({ kind: 'idle', text: 'Agent diam' });
		expect(statusMarker('done')).toEqual({ kind: 'done', text: 'Selesai' });
		expect(statusMarker('unknown')).toEqual({ kind: 'none', text: 'Tidak ada agent' });
		expect(statusMarker(null).kind).toBe('none');
	});
});

describe('nextBlockedAgent', () => {
	const rows = [row('a', 'p1'), row('a', 'p2'), row('b', 'p1')];
	it('returns null without blocked agents', () => {
		expect(nextBlockedAgent([], null)).toBeNull();
	});
	it('starts at the first without a current match', () => {
		expect(nextBlockedAgent(rows, null)).toBe(rows[0]);
		expect(nextBlockedAgent(rows, { session: 'x', paneId: 'p1' })).toBe(rows[0]);
	});
	it('moves to the next and wraps', () => {
		expect(nextBlockedAgent(rows, { session: 'a', paneId: 'p2' })).toBe(rows[2]);
		expect(nextBlockedAgent(rows, { session: 'b', paneId: 'p1' })).toBe(rows[0]);
	});
});

describe('filterByStatus', () => {
	const groups = groupSpaces([
		ws('main', 'idle', false),
		ws('w1', 'working', true),
		ws('w2', 'blocked', true),
		ws('o1', 'unknown', null),
		ws('o2', 'blocked', null)
	]);
	it('keeps everything for Semua', () => {
		expect(filterByStatus(groups, 'all')).toBe(groups);
	});
	it('Aktif keeps working and blocked spaces', () => {
		const g = filterByStatus(groups, 'active');
		expect(g[0].main).toBeUndefined();
		expect(g[0].worktrees.map((w) => w.id)).toEqual(['w1', 'w2']);
		expect(g[1].others.map((w) => w.id)).toEqual(['o2']);
	});
	it('Butuh kamu keeps blocked only and drops empty groups', () => {
		const g = filterByStatus(groups, 'blocked');
		expect(g.map((x) => [...x.worktrees, ...x.others].map((w) => w.id))).toEqual([['w2'], ['o2']]);
		expect(filterByStatus(groupSpaces([ws('o', 'idle', null)]), 'blocked')).toEqual([]);
	});
});

describe('spaceName', () => {
	it('uses the checkout folder for a linked worktree, the label otherwise', () => {
		expect(spaceName(ws('a', 'idle', true, 'a-dir'))).toBe('a-dir');
		expect(spaceName(ws('a', 'idle', true, ''))).toBe('a-dir');
		expect(spaceName(ws('b', 'idle', false, 'Main'))).toBe('Main');
		expect(spaceName(ws('c', 'idle', null, 'Other'))).toBe('Other');
	});
	it('shows a rename of a linked worktree, and the folder again once cleared', () => {
		expect(spaceName(ws('a', 'idle', true, 'Label A'))).toBe('Label A');
		expect(spaceFolder(ws('a', 'idle', true, 'Label A'))).toBe('a-dir');
		// A cleared rename sends the folder name as the label (spaceAutoName).
		expect(spaceName(ws('a', 'idle', true, 'a-dir'))).toBe('a-dir');
		expect(spaceFolder(ws('a', 'idle', true, 'a-dir'))).toBeNull();
		expect(spaceFolder(ws('b', 'idle', false, 'Main'))).toBeNull();
	});
});

describe('activeSpaceCwd', () => {
	const base = {
		name: 's',
		version: null,
		protocol: 19,
		tabs: [],
		focusedTabId: null,
		layoutArea: null,
		layout: null
	};
	it('prefers the focused pane of the focused space', () => {
		const v: SessionView = {
			...base,
			workspaces: [ws('w', 'idle', true)],
			panes: [
				pane({ id: 'p1', workspaceId: 'w', cwd: '/one' }),
				pane({ id: 'p2', workspaceId: 'w', cwd: '/two' }),
				pane({ id: 'p3', workspaceId: 'x', cwd: '/other' })
			],
			focusedWorkspaceId: 'w',
			focusedPaneId: 'p2'
		};
		expect(activeSpaceCwd(v)).toBe('/two');
		expect(activeSpaceCwd({ ...v, focusedPaneId: 'p3' })).toBe('/one');
	});
	it('falls back to the checkout path, then null', () => {
		const v: SessionView = {
			...base,
			workspaces: [ws('w', 'idle', true)],
			panes: [],
			focusedWorkspaceId: 'w',
			focusedPaneId: null
		};
		expect(activeSpaceCwd(v)).toBe('/repo/wt/w-dir/');
		expect(activeSpaceCwd({ ...v, focusedWorkspaceId: null })).toBeNull();
	});
});

describe('tabStatus', () => {
	it('takes the most urgent agent status in the tab', () => {
		const panes = [
			pane({ id: 'a', tabId: 't1', agent: 'claude', agentStatus: 'idle' }),
			pane({ id: 'b', tabId: 't1', agent: 'claude', agentStatus: 'working' }),
			pane({ id: 'c', tabId: 't2', agent: 'claude', agentStatus: 'blocked' }),
			pane({ id: 'd', tabId: 't1', agent: null, agentStatus: 'blocked' })
		];
		expect(tabStatus(panes, 't1')).toBe('working');
		expect(tabStatus(panes, 't2')).toBe('blocked');
		expect(tabStatus(panes, 't3')).toBe('unknown');
	});
});

describe('clampWidth', () => {
	it('keeps the sidebar between 200 and 600 px', () => {
		expect(clampWidth(100)).toBe(200);
		expect(clampWidth(250.4)).toBe(250);
		expect(clampWidth(900)).toBe(600);
		expect(clampWidth(NaN)).toBe(250);
	});
	it('keeps the sidebar at most half the window, never under 200 px', () => {
		expect(clampWidth(500, 800)).toBe(400);
		expect(clampWidth(300, 1600)).toBe(300);
		expect(clampWidth(300, 300)).toBe(200);
	});
});
