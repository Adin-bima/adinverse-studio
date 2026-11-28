import { beforeEach, describe, expect, test, vi } from 'vitest';
import { get } from 'svelte/store';

vi.mock('./api', async (orig) => ({
	...(await orig<typeof import('./api')>()),
	herdrCall: vi.fn().mockResolvedValue(null),
	setActiveSession: vi.fn().mockResolvedValue(undefined)
}));

import { focusSpace, jumpToAgent, openPane } from './navigate';
import { queuePanelOpen } from './queue';
import { activate } from './stores';

beforeEach(() => {
	vi.stubGlobal('window', { dispatchEvent: vi.fn() });
	vi.stubGlobal('CustomEvent', class { constructor(public type: string) {} });
	queuePanelOpen.set(true);
});

describe('the queue panel closes when the user navigates', () => {
	test('focusSpace', async () => {
		await focusSpace('s', 'w1');
		expect(get(queuePanelOpen)).toBe(false);
	});
	test('jumpToAgent', async () => {
		await jumpToAgent({ session: 's', workspaceId: 'w1', paneId: 'w1:p1' });
		expect(get(queuePanelOpen)).toBe(false);
	});
	test('openPane', async () => {
		await openPane({ session: 's', paneId: 'w1:p1' });
		expect(get(queuePanelOpen)).toBe(false);
	});
	test('a session tab click, even on the active tab', () => {
		activate('s');
		queuePanelOpen.set(true);
		activate('s');
		expect(get(queuePanelOpen)).toBe(false);
	});
});
