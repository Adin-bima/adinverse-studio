import { describe, expect, test } from 'vitest';
import {
	agentOrder,
	baseline,
	hasUnseen,
	isUnseen,
	jumpStale,
	markSeen,
	navigateAgent,
	paneKey,
	prune,
	settleLate,
	stepAgent,
	unseenWorkspaces,
	visiblePanes
} from './seen';
import type { AgentStatus, Pane, SessionView } from './types';

const pane = (id: string, status: AgentStatus, seq: number, tabId = 't1', agent = 'claude'): Pane => ({
	id,
	tabId,
	workspaceId: 'w1',
	agent,
	agentStatus: status,
	title: null,
	label: null,
	focused: false,
	cwd: null,
	stateChangeSeq: seq
});

const viewWith = (...panes: Pane[]): SessionView => ({
	name: 's',
	version: null,
	protocol: 19,
	workspaces: [],
	tabs: [],
	panes,
	focusedWorkspaceId: 'w1',
	focusedTabId: 't1',
	focusedPaneId: panes[0]?.id ?? null,
	layoutArea: null,
	layout: null
});

describe('seen', () => {
	test('baseline hides old changes, new change shows', () => {
		const s0 = baseline([viewWith(pane('p1', 'done', 4))], {});
		expect(isUnseen(pane('p1', 'done', 4), s0.s.p1)).toBe(false);
		expect(isUnseen(pane('p1', 'done', 5), s0.s.p1)).toBe(true);
		expect(isUnseen(pane('p1', 'working', 6), s0.s.p1)).toBe(false);
	});

	test('baseline keeps existing entries and skips plain panes', () => {
		const s = baseline([viewWith(pane('p1', 'done', 9), pane('p2', 'unknown', 0, 't1', ''))], {
			s: { p1: 2 }
		});
		expect(s.s).toEqual({ p1: 2 });
	});

	test('plain pane is never unseen', () => {
		const p = { ...pane('p1', 'done', 5), agent: null };
		expect(isUnseen(p, 1)).toBe(false);
	});

	test('markSeen is immutable', () => {
		const a = { s: { p1: 1 } };
		const b = markSeen(a, 's', pane('p1', 'done', 7));
		expect(a.s.p1).toBe(1);
		expect(b.s.p1).toBe(7);
	});

	test('hasUnseen aggregates', () => {
		const ps = [pane('a', 'working', 3), pane('b', 'done', 3)];
		expect(hasUnseen('s', ps, { s: { a: 1, b: 3 } })).toBe(false);
		expect(hasUnseen('s', ps, { s: { a: 1, b: 2 } })).toBe(true);
	});

	test('order: unseen, then blocked, then rest; step wraps', () => {
		const o = agentOrder(
			[viewWith(pane('a', 'working', 1), pane('b', 'blocked', 1), pane('c', 'done', 9))],
			{ s: { a: 1, b: 1, c: 1 } }
		);
		expect(o.map((r) => r.paneId)).toEqual(['c', 'b', 'a']);
		expect(stepAgent(o, o[2], 1)!.paneId).toBe('c');
		expect(stepAgent(o, null, -1)!.paneId).toBe('a');
		expect(stepAgent(o, null, 1)!.paneId).toBe('c');
		expect(stepAgent([], null, 1)).toBeNull();
	});

	test('visible panes only on active session, focused tab, focused window', () => {
		const v2tabs = viewWith(pane('p1', 'done', 1), pane('p2', 'done', 1), pane('p3', 'done', 1, 't2'));
		expect(visiblePanes(v2tabs, true, true)).toEqual(['p1', 'p2']);
		expect(visiblePanes(v2tabs, false, true)).toEqual([]);
		expect(visiblePanes(v2tabs, true, false)).toEqual([]);
	});

	test('zoom shows only the focused pane', () => {
		const v = viewWith(pane('p1', 'done', 1), pane('p2', 'done', 1));
		v.focusedPaneId = 'p2';
		v.layout = {
			tabId: 't1',
			workspaceId: 'w1',
			area: { x: 0, y: 0, width: 1, height: 1 },
			panes: [],
			splits: [],
			zoomed: true
		};
		expect(visiblePanes(v, true, true)).toEqual(['p2']);
	});

	test('next goes to the next unseen agent after the current one is seen', () => {
		const views = (seq: number) => [
			viewWith(
				pane('u1', 'done', seq),
				pane('u2', 'done', 5),
				pane('b', 'blocked', 1),
				pane('r', 'working', 1)
			)
		];
		const seen = { s: { u1: 1, u2: 1, b: 1, r: 1 } };
		const o1 = agentOrder(views(5), seen);
		expect(o1.map((r) => r.paneId)).toEqual(['u1', 'u2', 'b', 'r']);
		const first = navigateAgent(o1, null, 1)!;
		expect(first.paneId).toBe('u1');
		const o2 = agentOrder(views(5), { s: { ...seen.s, u1: 5 } });
		expect(navigateAgent(o2, first, 1)!.paneId).toBe('u2');
		const o3 = agentOrder(views(5), { s: { u1: 5, u2: 5, b: 1, r: 1 } });
		expect(navigateAgent(o3, o3[0], 1)!.paneId).toBe('u1');
	});

	test('counter below the saved one is a reset', () => {
		expect(isUnseen(pane('p', 'done', 2), 9)).toBe(true);
		expect(isUnseen(pane('p', 'blocked', 2), 9)).toBe(true);
		expect(isUnseen(pane('p', 'idle', 2), 9)).toBe(false);
		expect(isUnseen(pane('p', 'working', 2), 9)).toBe(false);
	});

	test('prune drops gone panes only for loaded sessions', () => {
		const seen = { s: { p1: 1, gone: 2 }, other: { x: 1 } };
		const out = prune([viewWith(pane('p1', 'done', 1))], seen);
		expect(out).toEqual({ s: { p1: 1 }, other: { x: 1 } });
		expect(prune([viewWith(pane('p1', 'done', 1))], out)).toBe(out);
	});

	test('prune keeps a session whose loaded view has no panes', () => {
		const seen = { s: { p1: 1 } };
		const empty = { ...viewWith(pane('p1', 'done', 1)), panes: [] };
		expect(prune([empty], seen)).toBe(seen);
	});

	test('panes first seen after the first snapshot start at 0', () => {
		const later = baseline([viewWith(pane('n', 'done', 3))], {}, () => false);
		expect(later.s.n).toBe(0);
		expect(isUnseen(pane('n', 'done', 3), later.s.n)).toBe(true);
	});

	test('late idle pane with a counter shows no ring; stale counter refresh settles', () => {
		const pending = new Set<string>();
		const late = (s: string, id: string) => pending.add(paneKey(s, id));
		// Agent seen late, idle, its counter still stale at 0.
		let seen = baseline([viewWith(pane('n', 'idle', 0))], {}, () => false, late);
		expect(seen.s.n).toBe(0);
		expect(pending.has(paneKey('s', 'n'))).toBe(true);
		// The snapshot after the status change brings the real counter while still idle.
		const refreshed = viewWith(pane('n', 'idle', 4));
		seen = settleLate([refreshed], seen, pending);
		expect(seen.s.n).toBe(4);
		expect(isUnseen(pane('n', 'idle', 4), seen.s.n)).toBe(false);
		expect(pending.size).toBe(0);
		// Settled: a real later change shows.
		expect(isUnseen(pane('n', 'idle', 6), seen.s.n)).toBe(true);
	});

	test('late idle pane with seq > 0 baselines to its counter', () => {
		const seen = baseline([viewWith(pane('n', 'idle', 3))], {}, () => false);
		expect(isUnseen(pane('n', 'idle', 3), seen.s.n)).toBe(false);
	});

	test('settleLate keeps a done refresh unseen and drops gone panes', () => {
		const pending = new Set([paneKey('s', 'n'), paneKey('s', 'gone')]);
		const seen = { s: { n: 0, gone: 0 } };
		const out = settleLate([viewWith(pane('n', 'done', 2))], seen, pending);
		expect(out).toBe(seen);
		expect(isUnseen(pane('n', 'done', 2), out.s.n)).toBe(true);
		expect(pending.size).toBe(0);
		const same = new Set([paneKey('s', 'n')]);
		expect(settleLate([viewWith(pane('n', 'idle', 0))], seen, same)).toBe(seen);
		expect(same.size).toBe(1);
	});

	test('unseenWorkspaces lists each space with an unseen agent once', () => {
		const a = { ...pane('a', 'done', 3), workspaceId: 'w1' };
		const b = { ...pane('b', 'done', 3), workspaceId: 'w1' };
		const c = { ...pane('c', 'done', 3), workspaceId: 'w2' };
		const ids = unseenWorkspaces('s', [a, b, c], { s: { a: 1, b: 1, c: 3 } });
		expect([...ids]).toEqual(['w1']);
		expect(unseenWorkspaces('x', [a], {}).size).toBe(0);
	});

	test('jump goes stale when focus moves on its own', () => {
		const j = { session: 's', paneId: 'a', at: 1000 };
		expect(jumpStale(j, { session: 's', paneId: 'b' }, 1200)).toBe(false);
		expect(jumpStale(j, { session: 's', paneId: 'b' }, 4000)).toBe(true);
		expect(jumpStale(j, { session: 's', paneId: 'a' }, 4000)).toBe(false);
	});
});
