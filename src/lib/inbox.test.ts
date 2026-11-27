import { describe, expect, test, vi } from 'vitest';
import { get } from 'svelte/store';
import { allState, applyAdded, badgeText, colorFor, groupEntries, kindName, iconFor, openEntry, relTime, unreadCount, validTarget } from './inbox';
import { views } from './stores';
import { jumpToAgent, navError } from './navigate';
import type { InboxEntry, SessionView } from './types';

vi.mock('./api', () => ({ inboxMarkRead: vi.fn(async () => 1), inboxList: vi.fn(), onInboxChanged: vi.fn() }));
vi.mock('./navigate', async () => {
	const { writable } = await import('svelte/store');
	return { jumpToAgent: vi.fn(async () => {}), navError: writable('') };
});
import * as api from './api';

function entry(id: string, read = false): InboxEntry {
	return { id, at: '2026-11-27T09:00:00', kind: 'message', title: id, body: '', place: null, target: null, read };
}

test('applyAdded dedupes and caps', () => {
	const list = Array.from({ length: 200 }, (_, i) => entry(`n${i}`));
	const next = applyAdded(list, entry('n200'));
	expect(next.length).toBe(200);
	expect(next[0].id).toBe('n1');
	expect(applyAdded(next, entry('n200')).length).toBe(200);
});
test('unread count', () => expect(unreadCount([entry('a', false), entry('b', true)])).toBe(1));
test('badge caps at 99+', () => {
	expect(badgeText(99)).toBe('99');
	expect(badgeText(100)).toBe('99+');
});
test('relative time', () => {
	const now = new Date('2026-11-27T10:00:00');
	expect(relTime('2026-11-27T09:59:30', now)).toBe('baru saja');
	expect(relTime('2026-11-27T09:55:00', now)).toBe('5 mnt lalu');
	expect(relTime('2026-11-27T07:00:00', now)).toBe('3 jam lalu');
	expect(relTime('2026-11-26T22:00:00', now)).toBe('kemarin');
	expect(relTime('2026-11-20T09:00:00', now)).toBe('20 Nov');
});
test('every kind has an icon', () => {
	for (const k of ['agentDone', 'agentBlocked', 'reminder', 'reminderMissed', 'alert', 'limit', 'queueDone', 'queueFailed', 'message'] as const)
		expect(iconFor(k)).toBeDefined();
});

const KINDS = ['agentDone', 'agentBlocked', 'reminder', 'reminderMissed', 'alert', 'limit', 'queueDone', 'queueFailed', 'message'] as const;
test('every kind has a color and a name', () => {
	for (const k of KINDS) {
		expect(colorFor(k)).toMatch(/^var\(--[a-z0-9-]+\)$/);
		expect(kindName(k)).not.toBe('');
	}
	expect(colorFor('agentDone')).not.toBe(colorFor('alert'));
});
test('groupEntries splits unread and read, newest first', () => {
	const g = groupEntries([entry('a', true), entry('b'), entry('c', true), entry('d')]);
	expect(g.fresh.map((e) => e.id)).toEqual(['d', 'b']);
	expect(g.older.map((e) => e.id)).toEqual(['c', 'a']);
});
test('allState is tri-state', () => {
	expect(allState(['a', 'b'], [])).toBe('none');
	expect(allState(['a', 'b'], ['a'])).toBe('some');
	expect(allState(['a', 'b'], ['b', 'a'])).toBe('all');
	expect(allState([], [])).toBe('none');
});

describe('validTarget', () => {
	const view = {
		workspaces: [{ id: 'w1' }],
		panes: [{ id: 'p1', workspaceId: 'w1' }]
	} as unknown as SessionView;
	const t = (over = {}) => ({ name: 's', workspaceId: 'w1', paneId: 'p1', ...over });
	test('accepts an existing target', () => expect(validTarget(t(), { s: view })).toBe(true));
	test('rejects unknown or detached session', () => {
		expect(validTarget(t({ name: 'x' }), { s: view })).toBe(false);
		expect(validTarget(t(), { s: undefined })).toBe(false);
		expect(validTarget(t({ name: '__proto__' }), {})).toBe(false);
	});
	test('rejects missing workspace, pane or mismatched pair', () => {
		expect(validTarget(t({ workspaceId: 'w9' }), { s: view })).toBe(false);
		expect(validTarget(t({ paneId: 'p9' }), { s: view })).toBe(false);
		const other = { workspaces: [{ id: 'w1' }, { id: 'w2' }], panes: [{ id: 'p1', workspaceId: 'w2' }] } as unknown as SessionView;
		expect(validTarget(t(), { s: other })).toBe(false);
	});
});

describe('openEntry', () => {
	const target = { name: 's', workspaceId: 'w1', paneId: 'p1' };
	const withTarget = (): InboxEntry => ({ ...entry('t'), target });
	test('false when the jump set a navigation error', async () => {
		views.set({ s: { workspaces: [{ id: 'w1' }], panes: [{ id: 'p1', workspaceId: 'w1' }] } as never });
		vi.mocked(jumpToAgent).mockImplementationOnce(async () => navError.set('gagal'));
		expect(await openEntry(withTarget())).toBe(false);
	});
	test('true when the jump worked', async () => {
		views.set({ s: { workspaces: [{ id: 'w1' }], panes: [{ id: 'p1', workspaceId: 'w1' }] } as never });
		navError.set('');
		expect(await openEntry(withTarget())).toBe(true);
		expect(get(navError)).toBe('');
	});
});
