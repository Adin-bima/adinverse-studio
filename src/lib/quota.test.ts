import { describe, expect, it } from 'vitest';
import type { GateUsageView } from './api';
import { quotaRows } from './quota';

const view = (over: Partial<GateUsageView>): GateUsageView => ({
	gates: [],
	holders: [],
	leases: [],
	waiters: [],
	pools: [],
	...over
});

describe('quotaRows', () => {
	it('quota_rows_order_and_full', () => {
		const v = view({
			gates: [
				{ gate: 'docker', inUse: 0, slots: 1 },
				{ gate: 'assistant:fe', inUse: 3, slots: 10 },
				{ gate: 'assistant:total', inUse: 6, slots: 12 },
				{ gate: 'browser', inUse: 2, slots: 4 },
				{ gate: 'heavy', inUse: 2, slots: 2 }
			],
			pools: [
				{ pool: 'admin', inUse: 1, total: 10 },
				{ pool: 'bo', inUse: 1, total: 10 }
			]
		});
		const rows = quotaRows(v);
		expect(rows.map((r) => r.key)).toEqual(['heavy', 'browser', 'asisten', 'admin', 'bo']);
		expect(rows.map((r) => r.value)).toEqual(['2/2', '2/4', '6/12', '1/10', '1/10']);
		expect(rows.map((r) => r.full)).toEqual([true, false, false, false, false]);
	});

	it('quota_without_assistant_and_pools', () => {
		const v = view({
			gates: [
				{ gate: 'heavy', inUse: 0, slots: 2 },
				{ gate: 'browser', inUse: 0, slots: 4 }
			]
		});
		expect(quotaRows(v).map((r) => r.key)).toEqual(['heavy', 'browser']);
	});

	it('null_view', () => {
		expect(quotaRows(null)).toEqual([]);
	});

	it('orders pools by name', () => {
		const v = view({
			pools: [
				{ pool: 'bo', inUse: 0, total: 3 },
				{ pool: 'admin', inUse: 3, total: 3 }
			]
		});
		const rows = quotaRows(v);
		expect(rows.map((r) => r.key)).toEqual(['admin', 'bo']);
		expect(rows[0].full).toBe(true);
	});
});
