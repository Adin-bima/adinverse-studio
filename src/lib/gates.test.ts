import { describe, expect, it } from 'vitest';
import type { GateUsageView, LeaseInfo } from './api';
import { usageItems } from './gates';

const NOW = 1_000_000;

function lease(over: Partial<LeaseInfo>): LeaseInfo {
	return {
		id: 's1',
		holder: { session: 'kerja', pane: 'w1:p2' },
		kind: 'slot',
		gate: 'browser',
		slot: 2,
		acquiredMs: NOW - 60_000,
		expiresMs: NOW + 12 * 60_000,
		...over
	} as LeaseInfo;
}

const base: GateUsageView = {
	gates: [
		{ gate: 'heavy', inUse: 1, slots: 2 },
		{ gate: 'browser', inUse: 4, slots: 4 },
		{ gate: 'docker', inUse: 0, slots: 1 }
	],
	holders: [],
	leases: [],
	waiters: [],
	pools: []
};

describe('usageItems', () => {
	it('shows heavy and browser, hides idle other gates', () => {
		const items = usageItems(base, NOW);
		expect(items.map((i) => i.text)).toEqual(['heavy 1/2', 'browser 4/4']);
		expect(items[0].full).toBe(false);
		expect(items[1].full).toBe(true);
	});

	it('shows other gates only when in use', () => {
		const v = { ...base, gates: [...base.gates, { gate: 'docker', inUse: 1, slots: 1 }] };
		expect(usageItems(v, NOW).map((i) => i.text)).toContain('docker 1/1');
	});

	it('adds an account item and lists holders in the title', () => {
		const v: GateUsageView = {
			...base,
			leases: [
				lease({}),
				lease({
					id: 'a1',
					kind: 'accounts',
					accounts: { admin: 'ADMIN3' },
					gate: undefined,
					slot: undefined,
					expiresMs: NOW + 14 * 60_000
				} as Partial<LeaseInfo>)
			]
		};
		const items = usageItems(v, NOW);
		expect(items.map((i) => i.text)).toContain('akun 1 dipinjam');
		const browser = items.find((i) => i.text.startsWith('browser'))!;
		expect(browser.title).toContain('kerja/w1:p2');
		expect(browser.title).toContain('browser slot 2 · kerja/w1:p2 · sisa 12 mnt');
		const akun = items.find((i) => i.text.startsWith('akun'))!;
		expect(akun.title).toContain('admin=ADMIN3 · kerja/w1:p2 · sisa 14 mnt');
	});
});
