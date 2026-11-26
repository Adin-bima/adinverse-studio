import { writable } from 'svelte/store';
import * as api from './api';

export type MemoryLevel = 'OK' | 'TIGHT' | 'LOW' | 'CRITICAL';

export type SessionLoad = { session: string; rssMb: number; panesCounted: number };

export type MemorySample = {
	atMs: number;
	availMb: number;
	totalMb: number;
	swapFreeMb: number;
	level: MemoryLevel;
	sessions: SessionLoad[];
};

export type MemoryStatus = { sample: MemorySample; history: [number, number][] };

/** `5,1` style: one decimal, comma separator. */
export function gb(mb: number): string {
	return (mb / 1024).toFixed(1).replace('.', ',');
}

/** Status bar text: `5,1 GB · LOW`; CRITICAL also spells out the state. */
export function memoryLabel(s: MemorySample): string {
	const base = `${gb(s.availMb)} GB · ${s.level}`;
	return s.level === 'CRITICAL' ? `${base} · memori kritis` : base;
}

/** Tooltip: machine totals and the load of each session. */
export function memoryTooltip(s: MemorySample): string {
	const head = `RAM tersedia ${gb(s.availMb)} GB · swap kosong ${gb(s.swapFreeMb)} GB`;
	if (s.sessions.length === 0) return `${head}\nBelum ada session aktif`;
	const lines = s.sessions.map(
		(x) => `${x.session}: ${gb(x.rssMb)} GB (${x.panesCounted} pane aktif)`
	);
	return [head, ...lines].join('\n');
}

export const memory = writable<MemorySample | null>(null);

export async function loadMemory() {
	const st = await api.memoryStatus();
	// A sample with no timestamp is the sampler's placeholder before its first tick.
	if (st.sample.atMs > 0) memory.set(st.sample);
}
