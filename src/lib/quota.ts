import type { GateUsageView } from './api';

export type QuotaRow = { key: string; value: string; full: boolean };

const row = (key: string, inUse: number, cap: number): QuotaRow => ({
	key,
	value: `${inUse}/${cap}`,
	full: inUse >= cap
});

/** Heavy and browser, the assistant total (when registered), then one row per account pool. */
export function quotaRows(v: GateUsageView | null): QuotaRow[] {
	if (!v) return [];
	const out: QuotaRow[] = [];
	for (const [gate, key] of [
		['heavy', 'heavy'],
		['browser', 'browser'],
		['assistant:total', 'asisten']
	] as const) {
		const g = v.gates.find((x) => x.gate === gate);
		if (g) out.push(row(key, g.inUse, g.slots));
	}
	for (const p of [...v.pools].sort((a, b) => a.pool.localeCompare(b.pool))) {
		out.push(row(p.pool, p.inUse, p.total));
	}
	return out;
}
