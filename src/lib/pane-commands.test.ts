import { get } from 'svelte/store';
import { beforeEach, expect, test, vi } from 'vitest';

vi.mock('./api', () => ({
	herdrCall: vi.fn(async () => ({})),
	errorText: (e: unknown) => String(e)
}));
import * as api from './api';
import { PRESETS } from './layouts';
import { confirmRequest } from './menu-store';
import { applyLayout, closePane, paneCall, paneName, splitPane, zoomPane } from './pane-commands';
import { views } from './stores';
import { toasts } from './toast';
import type { AgentStatus, Pane, SessionView } from './types';

const pane = (id: string, status: AgentStatus = 'idle', tabId = 't1'): Pane => ({
	id, tabId, workspaceId: 'w1', agent: 'claude', agentStatus: status, title: null, label: null,
	focused: false, cwd: '/p', stateChangeSeq: 0
});
const setPanes = (...panes: Pane[]) => views.set({ s: { name: 's', panes } as unknown as SessionView });
const calls = () => vi.mocked(api.herdrCall).mock.calls.map((c) => [c[1], c[2]]);

beforeEach(() => {
	vi.mocked(api.herdrCall).mockClear();
	toasts.set([]);
	confirmRequest.set(null);
	views.set({});
});

test('split and zoom send the herdr calls', async () => {
	await splitPane('s', pane('p1'), 'down');
	await zoomPane('s', pane('p1'));
	expect(calls()).toEqual([
		['pane.split', { target_pane_id: 'p1', direction: 'down', focus: true }],
		['pane.zoom', { pane_id: 'p1', mode: 'toggle' }]
	]);
});

test('a failed call becomes a toast', async () => {
	vi.mocked(api.herdrCall).mockRejectedValueOnce('boom');
	expect(await paneCall('s', 'pane.zoom', {})).toBeUndefined();
	expect(get(toasts).map((t) => t.text)).toEqual(['boom']);
});

test('close re-reads the pane: an agent that started working asks first', async () => {
	setPanes(pane('p1', 'working'));
	const done = closePane('s', pane('p1', 'idle'));
	await Promise.resolve();
	const req = get(confirmRequest);
	expect(req?.title).toBe('Tutup pane claude?');
	req?.resolve(null);
	await done;
	expect(calls()).toEqual([]);
});

test('close of an idle pane (or a confirmed working one) closes it', async () => {
	setPanes(pane('p1', 'idle'));
	await closePane('s', pane('p1', 'working'));
	expect(calls()).toEqual([['pane.close', { pane_id: 'p1' }]]);
	setPanes(pane('p2', 'working'));
	const done = closePane('s', pane('p2'));
	await Promise.resolve();
	get(confirmRequest)?.resolve({ checked: false });
	await done;
	expect(calls()[1]).toEqual(['pane.close', { pane_id: 'p2' }]);
});

test('layout apply refuses a layout with fewer leaves than panes', async () => {
	const two = PRESETS.find((p) => p.id === 'cols2')!.build();
	setPanes(pane('a'), pane('b'), pane('c'), pane('x', 'idle', 't2'));
	await applyLayout('s', pane('a'), two);
	expect(calls()).toEqual([]);
	expect(get(toasts)[0].text).toContain('tab punya 3 pane');
	setPanes(pane('a'), pane('b'), pane('x', 'idle', 't2'));
	await applyLayout('s', pane('a'), two);
	expect(calls()[0][0]).toBe('layout.apply');
	expect(calls()[0][1]).toMatchObject({ workspace_id: 'w1', tab_id: 't1', focus: true });
});

test('pane name falls back from label to title, agent and id', () => {
	expect(paneName({ ...pane('p1'), label: 'L', title: 'T' })).toBe('L');
	expect(paneName({ ...pane('p1'), title: 'T' })).toBe('T');
	expect(paneName(pane('p1'))).toBe('claude');
	expect(paneName({ ...pane('p1'), agent: null })).toBe('p1');
});
