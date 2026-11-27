import { writable } from 'svelte/store';

export type LimitLevel = 'OK' | 'TIGHT' | 'LOW' | 'CRITICAL';

export type LimitEvent = {
	waiterId: string;
	label: string;
	reason: string;
	level: LimitLevel;
	availGb: string;
	swapFreeGb: string;
	fitsWithSwap: boolean;
	confirms: number;
};

export type Limits = {
	okMb: number;
	tightMb: number;
	lowMb: number;
	heavySlots: number;
	browserSlots: number;
	gateSlots: Record<string, number>;
	heavyMarginMb: number;
	queueMaxActive: number;
	queueMinAvailMb: number;
	queueGapS: number;
};

export function dialogText(e: LimitEvent): {
	title: string;
	body: string;
	memory: string;
	swapNote: string | null;
} {
	return {
		title: 'Batas tercapai',
		body: `Batas tercapai: ${e.reason}. ${e.label} menunggu.`,
		memory: `RAM tersedia ${e.availGb} GB · swap kosong ${e.swapFreeGb} GB`,
		swapNote: e.fitsWithSwap ? 'Masih muat dengan swap (lebih lambat)' : null
	};
}

export function overrideSteps(e: LimitEvent): ('confirm' | 'critical')[] {
	return e.confirms === 2 ? ['confirm', 'critical'] : ['confirm'];
}

/** Text of the second confirmation step. */
export function criticalText(e: LimitEvent): string {
	return `Memori kritis (${e.availGb} GB tersisa). PC bisa hang. Tetap jalankan?`;
}

/** One dialog lists every held waiter: a waiter is kept once, in arrival order (newest last). */
export function addPending(list: LimitEvent[], e: LimitEvent): LimitEvent[] {
	return list.some((x) => x.waiterId === e.waiterId) ? list : [...list, e];
}

export function removePending(list: LimitEvent[], waiterId: string): LimitEvent[] {
	return list.some((x) => x.waiterId === waiterId) ? list.filter((x) => x.waiterId !== waiterId) : list;
}

/** "Lanjut sekali ini" targets one waiter: the one selected, else the oldest. */
export function overrideTarget(list: LimitEvent[], selectedId: string | null): LimitEvent | undefined {
	return list.find((e) => e.waiterId === selectedId) ?? list[0];
}

export type DialogView = { mode: 'main' | 'override' | 'limits'; stepIdx: number };

/** A confirmation for a waiter that is gone (granted or hung up) falls back to the main view. */
export function viewAfterListChange(view: DialogView, targetId: string | null, list: LimitEvent[]): DialogView {
	if (view.mode === 'override' && !list.some((e) => e.waiterId === targetId)) return { mode: 'main', stepIdx: 0 };
	return view;
}

/** Esc: the limits form and a confirmation step back to the main view; the main view means "Tahan dulu". */
export function escapeAction(mode: DialogView['mode']): 'back' | 'hold' {
	return mode === 'main' ? 'hold' : 'back';
}

export type LimitsForm = {
	queueMaxActive: string;
	queueMinAvail: string;
	queueGapS: string;
	heavyMargin: string;
	heavySlots: string;
	browserSlots: string;
};

const gbText = (mb: number) => (Math.round((mb / 1024) * 10) / 10).toString().replace('.', ',');

export function toLimitsForm(l: Limits): LimitsForm {
	return {
		queueMaxActive: String(l.queueMaxActive),
		queueMinAvail: gbText(l.queueMinAvailMb),
		queueGapS: String(l.queueGapS),
		heavyMargin: gbText(l.heavyMarginMb),
		heavySlots: String(l.heavySlots),
		browserSlots: String(l.browserSlots)
	};
}

const num = (s: string) => {
	const t = s.trim().replace(',', '.');
	return /^\d+(\.\d+)?$/.test(t) ? Number(t) : NaN;
};

export type FormResult = { ok: true; limits: Limits } | { ok: false; error: string };

/** Validates the form and applies it on top of `base` (thresholds not in the form stay). */
export function fromLimitsForm(base: Limits, f: LimitsForm): FormResult {
	const active = num(f.queueMaxActive);
	const minAvail = num(f.queueMinAvail);
	const gap = num(f.queueGapS);
	const margin = num(f.heavyMargin);
	const slots = num(f.heavySlots);
	const browser = num(f.browserSlots);
	if (!Number.isInteger(active) || active < 1 || active > 16)
		return { ok: false, error: 'Maks task aktif harus 1 sampai 16' };
	if (!Number.isInteger(slots) || slots < 1 || slots > 8) return { ok: false, error: 'Slot heavy harus 1 sampai 8' };
	if (!Number.isInteger(browser) || browser < 1 || browser > 8)
		return { ok: false, error: 'Slot browser harus 1 sampai 8' };
	if (!Number.isInteger(gap) || gap > 3600)
		return { ok: false, error: 'Jarak peluncuran harus 0 sampai 3600 detik' };
	if (!Number.isFinite(minAvail) || minAvail < 1) return { ok: false, error: 'Min RAM tersedia minimal 1 GB' };
	if (!Number.isFinite(margin) || margin < 0.5) return { ok: false, error: 'Margin heavy minimal 0,5 GB' };
	return {
		ok: true,
		limits: {
			...base,
			queueMaxActive: active,
			queueMinAvailMb: Math.round(minAvail * 1024),
			queueGapS: gap,
			heavyMarginMb: Math.round(margin * 1024),
			heavySlots: slots,
			browserSlots: browser
		}
	};
}

/** Waiters held right now and not yet answered; one dialog lists them all. */
export const pendingLimits = writable<LimitEvent[]>([]);
