import type { TeamMessageEvent } from './api';
import type { SidebarMode } from './studio-mode';

export const FLIGHT_MS = 500;
export const LINGER_MS = 800;
export const CHIP_MS = 2000;
export const MAX_FLIGHTS = 3;

export type MotionMode = 'move' | 'chip';

/** Chip (no movement) for reduced motion or a software-rendered window. */
export function motionMode(reducedMotion: boolean, renderMode: string | null): MotionMode {
	return reducedMotion || renderMode === 'cpu' || renderMode === 'no-compositing' ? 'chip' : 'move';
}

/** `y` is the row centre relative to the team group's `<ul>`. */
export type RowPos = { y: number; index: number; name: string };

export type FlightCtx = {
	session: string | null;
	mode: SidebarMode;
	openTeams: Set<string>;
	/** Team name -> pane -> position; only rows that are shown. */
	rows: Map<string, Map<string, RowPos>>;
	motion: MotionMode;
	active: number;
};

export type Flight = {
	id: number;
	team: string;
	from: string;
	to: string;
	motion: MotionMode;
	fromY: number;
	toY: number;
	arrow: '↑' | '↓';
	toName: string;
};

export function arrowFor(direction: string, fromIndex: number, toIndex: number): '↑' | '↓' {
	if (direction === 'tugas') return '↓';
	if (direction === 'laporan') return '↑';
	return toIndex > fromIndex ? '↓' : '↑';
}

export function planFlight(ev: TeamMessageEvent, ctx: FlightCtx, nextId: number): Flight | null {
	if (ev.session !== ctx.session || ctx.mode !== 'studio') return null;
	if (!ctx.openTeams.has(ev.team) || ctx.active >= MAX_FLIGHTS) return null;
	const rows = ctx.rows.get(ev.team);
	const from = rows?.get(ev.from);
	const to = rows?.get(ev.to);
	if (!from || !to) return null;
	return {
		id: nextId,
		team: ev.team,
		from: ev.from,
		to: ev.to,
		motion: ctx.motion,
		fromY: from.y,
		toY: to.y,
		arrow: arrowFor(ev.direction, from.index, to.index),
		toName: to.name
	};
}

export type Phase = 'fly' | 'linger' | 'chip';
type Live = { flight: Flight; phase: Phase };

/** Rows to ring while flights run; the receiver wins over the sender for the same pane. */
export function rowMarks(flights: Live[]): Map<string, 'from' | 'to'> {
	const out = new Map<string, 'from' | 'to'>();
	for (const { flight, phase } of flights) {
		if (phase === 'chip') continue;
		if (phase === 'fly' && out.get(flight.from) !== 'to') out.set(flight.from, 'from');
		out.set(flight.to, 'to');
	}
	return out;
}

/** Sender pane -> `<arrow> <receiver>` while a flight is in its chip phase; newest wins. */
export function chipsOf(flights: Live[]): Map<string, string> {
	const out = new Map<string, string>();
	const chips = flights.filter((f) => f.phase === 'chip').sort((a, b) => a.flight.id - b.flight.id);
	for (const { flight } of chips) out.set(flight.from, `${flight.arrow} ${flight.toName}`);
	return out;
}

/** Row positions from measured DOM boxes (`offsetTop`, `offsetHeight`), in DOM order. */
export function rowsFromLayout(
	items: { pane: string; top: number; height: number; name: string }[]
): Map<string, RowPos> {
	return new Map(items.map((it, index) => [it.pane, { y: it.top + it.height / 2, index, name: it.name }]));
}
