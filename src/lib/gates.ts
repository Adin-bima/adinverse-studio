import { writable } from 'svelte/store';
import type { GateUsageView, LeaseInfo } from './api';

export const gateUsage = writable<GateUsageView | null>(null);

export type UsageItem = { text: string; full: boolean; title: string };

const ALWAYS = ['heavy', 'browser'];

function remaining(expiresMs: number, nowMs: number): string {
	return `sisa ${Math.max(0, Math.ceil((expiresMs - nowMs) / 60_000))} mnt`;
}

function leaseLine(l: LeaseInfo, nowMs: number): string {
	const who = `${l.holder.session}/${l.holder.pane}`;
	const what =
		l.kind === 'slot'
			? `${l.gate} slot ${l.slot}`
			: Object.entries(l.accounts)
					.map(([pool, account]) => `${pool}=${account}`)
					.join(', ');
	return `${what} · ${who} · ${remaining(l.expiresMs, nowMs)}`;
}

/** Status bar items: heavy and browser always, other gates only while in use, plus borrowed accounts. */
export function usageItems(v: GateUsageView, nowMs: number): UsageItem[] {
	const items: UsageItem[] = [];
	for (const g of v.gates) {
		if (!ALWAYS.includes(g.gate) && g.inUse <= 0) continue;
		const lines = v.leases
			.filter((l) => l.kind === 'slot' && l.gate === g.gate)
			.map((l) => leaseLine(l, nowMs));
		items.push({
			text: `${g.gate} ${g.inUse}/${g.slots}`,
			full: g.inUse >= g.slots,
			title: lines.length ? lines.join('\n') : `${g.gate}: ${g.inUse} dari ${g.slots} slot terpakai`
		});
	}
	const acc = v.leases.filter((l) => l.kind === 'accounts');
	if (acc.length) {
		items.push({
			text: `akun ${acc.length} dipinjam`,
			full: false,
			title: acc.map((l) => leaseLine(l, nowMs)).join('\n')
		});
	}
	return items;
}
