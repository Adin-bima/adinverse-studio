import { expect, test, vi } from 'vitest';
import { buildItems, rankItems, teamAutoItems, type PaletteCtx, type PaletteHandlers, type PaletteItem } from './palette';
import type { Team } from './api';
import type { SessionView, Workspace } from './types';

const item = (id: string, kind: PaletteItem['kind'], title: string, sub?: string): PaletteItem => ({
	id,
	kind,
	title,
	sub,
	run: () => {}
});

test('spaces and agents rank above actions on equal score', () => {
	const items = [item('a', 'action', 'Split ke kanan'), item('s', 'space', 'split-view')];
	const r = rankItems(items, 'split');
	expect(r[0].kind).toBe('space');
	expect(rankItems(items, 'zzz')).toEqual([]);
});

test('empty query: spaces and agents first, limit applies', () => {
	const items = [item('a', 'action', 'Zoom pane'), item('g', 'agent', 'x'), item('s', 'space', 'y')];
	expect(rankItems(items, '').map((i) => i.id)).toEqual(['g', 's', 'a']);
	expect(rankItems(items, '', 2)).toHaveLength(2);
});

test('sub text matches too', () => {
	const r = rankItems([item('g', 'agent', 'fix the bug', 'dev › billing')], 'billing');
	expect(r).toHaveLength(1);
});

const handlers = (): PaletteHandlers =>
	Object.fromEntries(
		[
			'focusSpace', 'jumpToAgent', 'openSession', 'focusTab', 'newSpace', 'newWorktree', 'newTeam', 'newTab',
			'splitRight', 'splitDown', 'zoomPane', 'closePane', 'applyPreset', 'applySaved',
			'stopSession', 'toggleMirror', 'toggleSidebar'
		].map((k) => [k, vi.fn()])
	) as unknown as PaletteHandlers;

const ws = (i: number): Workspace => ({
	id: `w${i}`, number: i, label: `as-${i}-thing`, agentStatus: 'idle', activeTabId: `t${i}`, focused: i === 0, worktree: null
});
const view = (name: string, n: number): SessionView => ({
	name, version: null, protocol: 19,
	workspaces: Array.from({ length: n }, (_, i) => ws(i)),
	tabs: Array.from({ length: n }, (_, i) => ({ id: `t${i}`, workspaceId: `w${i}`, label: null, number: 1, paneCount: 1 })),
	panes: Array.from({ length: n }, (_, i) => ({
		id: `p${i}`, tabId: `t${i}`, workspaceId: `w${i}`, agent: 'claude', agentStatus: 'idle' as const,
		title: `Working on as-${i}`, label: null, focused: false, cwd: null, stateChangeSeq: 0
	})),
	focusedWorkspaceId: 'w0', focusedTabId: 't0', focusedPaneId: 'p0', layoutArea: null, layout: null
});

test('buildItems covers spaces, agents, sessions, tabs, actions, saved layouts and extra', () => {
	const extra = item('x', 'action', 'Dari fitur lain');
	const ctx: PaletteCtx = {
		views: [view('dev', 2)], active: 'dev', layouts: [{ name: 'punyaku', root: { type: 'pane' } }, { name: 'rusak', root: {} }], handlers: handlers(), extra: [extra]
	};
	const items = buildItems(ctx);
	const titles = items.map((i) => i.title);
	expect(titles).toContain('dev › as-1-thing');
	expect(items.filter((i) => i.kind === 'agent')[0].title).toBe('Working on as-0');
	expect(items.filter((i) => i.kind === 'tab')).toHaveLength(1);
	for (const t of ['Space baru', 'Worktree baru…', 'Tim baru…', 'Tab baru', 'Split ke kanan', 'Split ke bawah', 'Zoom pane', 'Tutup pane', 'Terapkan layout: punyaku', 'Terapkan layout: 2 kolom', 'Stop session…', 'Tukar sisi layout', 'Tampil/sembunyikan sidebar']) {
		expect(titles).toContain(t);
	}
	expect(titles).not.toContain('Terapkan layout: rusak');
	expect(items.at(-1)).toBe(extra);
	items.find((i) => i.id === 'space:dev:w1')!.run();
	expect(ctx.handlers.focusSpace).toHaveBeenCalledWith('dev', 'w1');
});

test('150 spaces ranked under 10ms', () => {
	const ctx: PaletteCtx = { views: [view('dev', 150)], active: 'dev', layouts: [], handlers: handlers() };
	const items = buildItems(ctx);
	rankItems(items, 'as-28');
	const t = performance.now();
	rankItems(items, 'as-28');
	expect(performance.now() - t).toBeLessThan(10);
});

test('teamAutoItems: mode, pause and approvals per live team of the session', () => {
	const t = (name: string, over: Partial<Team>) => ({ name, session: 'dev', closed: false, mode: 'manual', paused: false, ...over }) as unknown as Team;
	const h = { openApprovals: vi.fn(), openMode: vi.fn(), setManual: vi.fn(), pause: vi.fn(), resume: vi.fn() };
	const items = teamAutoItems(
		[t('epic-toko', {}), t('bugfix', { mode: 'fullAuto', paused: true }), t('lama', { closed: true }), t('lain', {})].map((x) =>
			x.name === 'lain' ? ({ ...x, session: 'other' } as Team) : x
		),
		'dev',
		2,
		h
	);
	const titles = items.map((i) => i.title);
	expect(titles).toEqual([
		'Approval tim (2)…',
		'Mode tim epic-toko: Full auto…',
		'Jeda tim epic-toko',
		'Mode tim bugfix: Manual',
		'Lanjutkan tim bugfix'
	]);
	items[1].run();
	expect(h.openMode).toHaveBeenCalledWith('dev', 'epic-toko');
	items[3].run();
	expect(h.setManual).toHaveBeenCalledWith('dev', 'bugfix');
	items[4].run();
	expect(h.resume).toHaveBeenCalledWith('dev', 'bugfix');
	expect(teamAutoItems([], 'dev', 0, h)).toEqual([]);
});
