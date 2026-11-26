import { describe, expect, test } from 'vitest';
import { reminderPaletteCommands, reminderRows, type Reminder } from './reminders';

const rem = (id: string, at: string, over: Partial<Reminder> = {}): Reminder => ({
	id,
	at,
	message: `pesan ${id}`,
	title: null,
	origin: {},
	created: '2026-11-27T07:00:00',
	state: 'active',
	fired: false,
	...over
});

describe('reminderRows', () => {
	test('rows use Hari ini / Besok', () => {
		const now = new Date('2026-11-27T08:00:00');
		const rows = reminderRows(
			[rem('a', '2026-11-27T09:00:00'), rem('b', '2026-11-28T09:00:00')],
			now
		);
		expect(rows.map((r) => r.when)).toEqual(['Hari ini 09:00', 'Besok 09:00']);
	});

	test('later days use Indonesian day and month names', () => {
		const now = new Date('2026-11-27T08:00:00');
		expect(reminderRows([rem('a', '2026-11-30T09:05:00')], now)[0].when).toBe('Sen 30 Nov 09:05');
		expect(reminderRows([rem('a', '2026-12-05T18:00:00')], now)[0].when).toBe('Sab 5 Des 18:00');
	});

	test('sorted by time, full text kept, overdue flagged', () => {
		const now = new Date('2026-11-27T10:00:00');
		const long = 'x'.repeat(300);
		const rows = reminderRows(
			[rem('late', '2026-11-27T11:00:00', { message: long }), rem('old', '2026-11-27T09:00:00')],
			now
		);
		expect(rows.map((r) => r.id)).toEqual(['old', 'late']);
		expect(rows.map((r) => r.overdue)).toEqual([true, false]);
		expect(rows[1].text).toBe(long);
	});

	test('fired reminder is overdue even if snoozed time is ahead of nothing', () => {
		const now = new Date('2026-11-27T08:00:00');
		expect(reminderRows([rem('a', '2026-11-27T09:00:00', { fired: true })], now)[0].overdue).toBe(
			true
		);
	});

	test('done reminders are hidden', () => {
		const now = new Date('2026-11-27T08:00:00');
		expect(reminderRows([rem('a', '2026-11-27T09:00:00', { state: 'done' })], now)).toEqual([]);
	});
});

describe('palette commands', () => {
	test('create reminder descriptor', () => {
		let called = 0;
		const cmds = reminderPaletteCommands({ create: () => called++ });
		expect(cmds.map((c) => [c.id, c.kind, c.title])).toEqual([['action:reminder.create', 'action', 'Buat pengingat…']]);
		cmds[0].run();
		expect(called).toBe(1);
	});
});
