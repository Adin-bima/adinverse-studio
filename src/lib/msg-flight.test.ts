import { describe, expect, it } from 'vitest';
import type { TeamMessageEvent } from './api';
import {
	MAX_FLIGHTS,
	arrowFor,
	rowsFromLayout,
	chipsOf,
	motionMode,
	planFlight,
	rowMarks,
	type Flight,
	type FlightCtx,
	type Phase,
	type RowPos
} from './msg-flight';

const ROWS = new Map<string, RowPos>([
	['w1:p1', { y: 24, index: 0, name: 'Orchestrator' }],
	['w1:p2', { y: 80, index: 1, name: 'Senior FE' }],
	['w2:p1', { y: 136, index: 2, name: 'fe-1' }]
]);

const ctx = (over: Partial<FlightCtx> = {}): FlightCtx => ({
	session: 'kerja',
	mode: 'studio',
	openTeams: new Set(['epic-toko']),
	rows: new Map([['epic-toko', ROWS]]),
	motion: 'move',
	active: 0,
	...over
});

const ev = (over: Partial<TeamMessageEvent> = {}): TeamMessageEvent => ({
	session: 'kerja',
	team: 'epic-toko',
	from: 'w1:p2',
	to: 'w2:p1',
	direction: 'tugas',
	task: 'fe-1',
	atMs: 1,
	...over
});

const flight = (id: number, from: string, to: string, toName = 'fe-1'): Flight => ({
	id,
	team: 'epic-toko',
	from,
	to,
	motion: 'move',
	fromY: 0,
	toY: 0,
	arrow: '↓',
	toName
});

describe('planFlight', () => {
	it('plans_move_flight', () => {
		expect(planFlight(ev(), ctx(), 7)).toEqual({
			id: 7,
			team: 'epic-toko',
			from: 'w1:p2',
			to: 'w2:p1',
			motion: 'move',
			fromY: 80,
			toY: 136,
			arrow: '↓',
			toName: 'fe-1'
		});
	});

	it('arrow_rules', () => {
		expect(arrowFor('laporan', 2, 1)).toBe('↑');
		expect(arrowFor('tugas', 2, 1)).toBe('↓');
		expect(arrowFor('pesan', 0, 2)).toBe('↓');
		expect(arrowFor('pesan', 2, 0)).toBe('↑');
		const p = planFlight(ev({ direction: 'laporan', from: 'w2:p1', to: 'w1:p2' }), ctx(), 1);
		expect(p?.arrow).toBe('↑');
	});

	it('skips_when_not_visible', () => {
		expect(planFlight(ev({ session: 'lain' }), ctx(), 1)).toBeNull();
		expect(planFlight(ev(), ctx({ mode: 'default' }), 1)).toBeNull();
		expect(planFlight(ev(), ctx({ openTeams: new Set() }), 1)).toBeNull();
		expect(planFlight(ev({ to: 'w9:p9' }), ctx(), 1)).toBeNull();
		expect(planFlight(ev({ from: 'studio' }), ctx(), 1)).toBeNull();
		expect(planFlight(ev({ team: 'lain' }), ctx(), 1)).toBeNull();
	});

	it('max_three_flights', () => {
		expect(MAX_FLIGHTS).toBe(3);
		expect(planFlight(ev(), ctx({ active: 3 }), 1)).toBeNull();
		expect(planFlight(ev(), ctx({ active: 2 }), 1)).not.toBeNull();
	});

	it('uses chip motion from ctx', () => {
		expect(planFlight(ev(), ctx({ motion: 'chip' }), 1)?.motion).toBe('chip');
	});
});

describe('motionMode', () => {
	it('motion_mode', () => {
		expect(motionMode(true, 'default')).toBe('chip');
		expect(motionMode(false, 'cpu')).toBe('chip');
		expect(motionMode(false, 'no-compositing')).toBe('chip');
		expect(motionMode(false, 'no-dmabuf')).toBe('move');
		expect(motionMode(false, null)).toBe('move');
	});
});

describe('rowMarks and chipsOf', () => {
	const fly = (f: Flight, phase: Phase = 'fly') => ({ flight: f, phase });

	it('marks_merge_and_clear', () => {
		const marks = rowMarks([fly(flight(1, 'A', 'B')), fly(flight(2, 'B', 'C'))]);
		expect(Object.fromEntries(marks)).toEqual({ A: 'from', B: 'to', C: 'to' });
		expect(Object.fromEntries(rowMarks([fly(flight(1, 'A', 'B'), 'linger')]))).toEqual({ B: 'to' });
		expect(rowMarks([]).size).toBe(0);
		expect(rowMarks([fly(flight(1, 'A', 'B'), 'chip')]).size).toBe(0);
	});

	it('chips_of', () => {
		expect(Object.fromEntries(chipsOf([fly(flight(1, 'A', 'B'), 'chip')]))).toEqual({ A: '↓ fe-1' });
		expect(chipsOf([fly(flight(1, 'A', 'B'), 'fly')]).size).toBe(0);
		const latest = chipsOf([
			fly(flight(1, 'A', 'B', 'x'), 'chip'),
			fly(flight(2, 'A', 'C', 'y'), 'chip')
		]);
		expect(latest.get('A')).toBe('↓ y');
	});
});

describe('rows_from_layout', () => {
	it('centre and order', () => {
		const m = rowsFromLayout([
			{ pane: 'a', top: 0, height: 56, name: 'Orkestrator' },
			{ pane: 'b', top: 56, height: 40, name: 'Senior FE' }
		]);
		expect(m.get('a')).toEqual({ y: 28, index: 0, name: 'Orkestrator' });
		expect(m.get('b')).toEqual({ y: 76, index: 1, name: 'Senior FE' });
	});
});
