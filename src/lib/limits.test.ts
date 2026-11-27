import { describe, expect, test } from 'vitest';
import {
	addPending,
	dialogText,
	overrideSteps,
	removePending,
	escapeAction,
	overrideTarget,
	viewAfterListChange,
	toLimitsForm,
	fromLimitsForm,
	type Limits,
	type LimitEvent
} from './limits';

const ev = (over: Partial<LimitEvent> = {}): LimitEvent => ({
	waiterId: 'w1',
	label: 'Refactor sidebar',
	reason: '2 task aktif · tersedia 5,1 GB',
	level: 'LOW',
	availGb: '5,1',
	swapFreeGb: '7,8',
	fitsWithSwap: false,
	confirms: 1,
	...over
});

describe('limit dialog text', () => {
	test('dialog text and swap note', () => {
		const t = dialogText(
			ev({ fitsWithSwap: true })
		);
		expect(t.title).toBe('Batas tercapai');
		expect(t.body).toBe('Batas tercapai: 2 task aktif · tersedia 5,1 GB. Refactor sidebar menunggu.');
		expect(t.memory).toBe('RAM tersedia 5,1 GB · swap kosong 7,8 GB');
		expect(t.swapNote).toBe('Masih muat dengan swap (lebih lambat)');
		expect(dialogText(ev()).swapNote).toBeNull();
	});

	test('critical without swap needs two confirmations', () => {
		expect(overrideSteps(ev({ level: 'CRITICAL', confirms: 2 }))).toEqual(['confirm', 'critical']);
		expect(overrideSteps(ev({ level: 'CRITICAL', confirms: 1 }))).toEqual(['confirm']);
	});
});

describe('coalescing', () => {
	test('one entry per waiter, newest last and shown', () => {
		let l = addPending([], ev({ waiterId: 'a', label: 'A' }));
		l = addPending(l, ev({ waiterId: 'b', label: 'B', reason: 'slot heavy penuh (2/2)' }));
		l = addPending(l, ev({ waiterId: 'b', label: 'B', reason: 'slot heavy penuh (2/2)' }));
		expect(l.map((e) => e.waiterId)).toEqual(['a', 'b']);
		const t = dialogText(l[l.length - 1]);
		expect(t.body).toContain('slot heavy penuh');
	});

	test('cleared waiter drops out', () => {
		const l = addPending(addPending([], ev({ waiterId: 'a' })), ev({ waiterId: 'b' }));
		expect(removePending(l, 'a').map((e) => e.waiterId)).toEqual(['b']);
		expect(removePending(l, 'zzz')).toHaveLength(2);
	});
});

describe('limits form', () => {
	const l: Limits = {
		okMb: 8192,
		tightMb: 6144,
		lowMb: 4096,
		heavySlots: 2,
		browserSlots: 4,
		gateSlots: { docker: 2 },
		heavyMarginMb: 4096,
		queueMaxActive: 2,
		queueMinAvailMb: 6144,
		queueGapS: 120
	};
	test('form shows GB with comma and round-trips', () => {
		const f = toLimitsForm(l);
		expect(f.queueMinAvail).toBe('6');
		expect(f.heavyMargin).toBe('4');
		expect(fromLimitsForm(l, f)).toEqual({ ok: true, limits: l });
	});
	test('browser slots in form, gateSlots kept from base', () => {
		const f = toLimitsForm(l);
		expect(f.browserSlots).toBe('4');
		const r = fromLimitsForm(l, { ...f, browserSlots: '6' });
		expect(r.ok && r.limits.browserSlots).toBe(6);
		expect(r.ok && r.limits.gateSlots).toEqual({ docker: 2 });
		expect(fromLimitsForm(l, { ...f, browserSlots: '9' })).toEqual({
			ok: false,
			error: 'Slot browser harus 1 sampai 8'
		});
	});
	test('rejects bad numbers', () => {
		const f = { ...toLimitsForm(l), queueMinAvail: 'abc' };
		expect(fromLimitsForm(l, f).ok).toBe(false);
		const g = { ...toLimitsForm(l), queueMaxActive: '0' };
		expect(fromLimitsForm(l, g).ok).toBe(false);
	});
	test('accepts comma decimals', () => {
		const f = { ...toLimitsForm(l), queueMinAvail: '6,5' };
		const r = fromLimitsForm(l, f);
		expect(r.ok && r.limits.queueMinAvailMb).toBe(6656);
	});
});

describe('override target and view', () => {
	const a = ev({ waiterId: 'a', confirms: 1 });
	const b = ev({ waiterId: 'b', confirms: 2, level: 'CRITICAL' });
	test('defaults to the oldest, follows the selection', () => {
		expect(overrideTarget([a, b], null)?.waiterId).toBe('a');
		expect(overrideTarget([a, b], 'b')?.waiterId).toBe('b');
		expect(overrideTarget([a, b], 'gone')?.waiterId).toBe('a');
		expect(overrideTarget([], null)).toBeUndefined();
		expect(overrideSteps(overrideTarget([a, b], 'a')!)).toEqual(['confirm']);
		expect(overrideSteps(overrideTarget([a, b], 'b')!)).toEqual(['confirm', 'critical']);
	});
	test('confirmation survives new waiters, resets when its target leaves', () => {
		const v = { mode: 'override', stepIdx: 1 } as const;
		expect(viewAfterListChange(v, 'a', [a, b])).toBe(v);
		expect(viewAfterListChange(v, 'a', [b])).toEqual({ mode: 'main', stepIdx: 0 });
		const lim = { mode: 'limits', stepIdx: 0 } as const;
		expect(viewAfterListChange(lim, 'a', [b])).toBe(lim);
	});
	test('escape', () => {
		expect(escapeAction('limits')).toBe('back');
		expect(escapeAction('main')).toBe('hold');
		expect(escapeAction('override')).toBe('back');
	});
});

describe('form bounds', () => {
	const base: Limits = {
		okMb: 8192, tightMb: 6144, lowMb: 4096, heavySlots: 2, browserSlots: 4, gateSlots: {}, heavyMarginMb: 4096,
		queueMaxActive: 2, queueMinAvailMb: 6144, queueGapS: 120
	};
	test.each([
		['heavySlots', '9'],
		['heavySlots', '0'],
		['browserSlots', '0'],
		['browserSlots', '9'],
		['queueMaxActive', '17'],
		['queueGapS', '3601'],
		['queueMinAvail', '0,5'],
		['heavyMargin', '0,4']
	])('rejects %s=%s', (k, v) => {
		expect(fromLimitsForm(base, { ...toLimitsForm(base), [k]: v }).ok).toBe(false);
	});
});

describe('raise re-ask sequence', () => {
	test('cleared then reached keeps the waiter listed', () => {
		let l = addPending([], ev({ waiterId: 'a' }));
		l = addPending(l, ev({ waiterId: 'b' }));
		// Backend after a raise: cleared for each asked waiter, then reached for those still held.
		l = removePending(removePending(l, 'a'), 'b');
		expect(l).toEqual([]);
		l = addPending(l, ev({ waiterId: 'a', reason: 'baru' }));
		expect(l.map((e) => e.waiterId)).toEqual(['a']);
		expect(l[0].reason).toBe('baru');
	});
});
