import { writable } from 'svelte/store';
import type { LeaseInfo, SlotHolder } from './api';
import type { Limits } from './limits';
import { actionItem, type PaletteItem } from './palette';
import type { SessionLoad } from './memory';
import { countBySession, type SessionCount } from './other-sessions';
import type { SessionView } from './types';

export type TaskSpec = {
	title: string;
	prompt: string;
	session: string;
	cwd: string;
	branch: string | null;
	agent: string;
};

export type TaskState =
	| { kind: 'queued' }
	| { kind: 'launching' }
	| { kind: 'active' }
	| { kind: 'done' }
	| { kind: 'failed'; message: string }
	| { kind: 'cancelled' }
	/** Written by a newer version; counted as running. */
	| { kind: 'unknown' };

export type QueuedTask = {
	id: string;
	spec: TaskSpec;
	state: TaskState;
	created: string;
	launched: string | null;
	finished: string | null;
	workspaceId: string | null;
	paneId: string | null;
	seenWorking: boolean;
	/** herdr confirmed the agent ready and the prompt went out. */
	agentReady?: boolean;
	/** A problem on a task that still runs, e.g. the prompt did not go out. */
	message?: string | null;
};

/** `corrupt`: queue.json could not be read; the last good content is shown, paused. */
export type QueueFile = { tasks: QueuedTask[]; paused: boolean; corrupt?: boolean };

export type RowGroup = 'running' | 'queued' | 'finished';

export type QueueRow = {
	task: QueuedTask;
	group: RowGroup;
	/** 1-based place among queued tasks. */
	position: number | null;
	/** Where it runs: `session › folder`, or the new worktree's branch. */
	place: string;
	status: string;
};

const RUNNING = new Set(['launching', 'active', 'unknown']);

const time = (iso: string | null) => (iso ? new Date(iso).getTime() : 0);

/** `baru`, `18 m`, `1 j 5 m`. */
export function elapsedText(fromIso: string | null, now: Date): string {
	const mins = Math.floor((now.getTime() - time(fromIso)) / 60_000);
	if (!fromIso || mins < 1) return 'baru';
	if (mins < 60) return `${mins} m`;
	return `${Math.floor(mins / 60)} j ${mins % 60} m`;
}

const hhmm = (iso: string | null) => {
	if (!iso) return '';
	const d = new Date(iso);
	return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
};

function baseName(path: string): string {
	const parts = path.split(/[\\/]/).filter(Boolean);
	return parts.at(-1) ?? path;
}

export function placeText(s: TaskSpec): string {
	return s.branch ? `worktree baru · ${s.branch}` : `${s.session} › ${baseName(s.cwd)}`;
}

export function statusText(t: QueuedTask, now: Date): string {
	switch (t.state.kind) {
		case 'queued':
			return 'antre';
		case 'launching':
			return 'meluncur';
		case 'active':
			return elapsedText(t.launched, now);
		case 'done':
			return `selesai ${hhmm(t.finished)}`.trim();
		case 'failed':
			return `gagal: ${t.state.message}`;
		case 'cancelled':
			return 'dibatalkan';
		case 'unknown':
			return 'tidak dikenal';
	}
}

/** Status of the queue head while every task slot is taken. That wait has no dialog, so the
 * panel says it: `menunggu slot 2/2`. `maxActive` is left out while the queue is paused. */
export function headWaitText(tasks: QueuedTask[], maxActive?: number): string | null {
	if (!maxActive) return null;
	const running = runningCount(tasks);
	return running >= maxActive ? `menunggu slot ${running}/${maxActive}` : null;
}

/** Running first (oldest launch first), then queued in queue order, then finished (newest
 * first). Titles are passed through untouched; the panel wraps them. */
export function queueRows(tasks: QueuedTask[], now = new Date(), maxActive?: number): QueueRow[] {
	const row = (task: QueuedTask, group: RowGroup, position: number | null): QueueRow => ({
		task,
		group,
		position,
		place: placeText(task.spec),
		status: statusText(task, now)
	});
	const running = tasks
		.filter((t) => RUNNING.has(t.state.kind))
		.sort((a, b) => time(a.launched) - time(b.launched))
		.map((t) => row(t, 'running', null));
	const queued = tasks.filter((t) => t.state.kind === 'queued').map((t, i) => row(t, 'queued', i + 1));
	const wait = headWaitText(tasks, maxActive);
	if (wait && queued[0]) queued[0].status = wait;
	const finished = tasks
		.filter((t) => !RUNNING.has(t.state.kind) && t.state.kind !== 'queued')
		.sort((a, b) => time(b.finished) - time(a.finished))
		.map((t) => row(t, 'finished', null));
	return [...running, ...queued, ...finished];
}

/** A running task whose agent never got ready: it keeps its slot until the space closes. */
export function needsClose(t: QueuedTask): boolean {
	return t.state.kind === 'active' && !t.agentReady && !t.seenWorking;
}

export function queuedCount(tasks: QueuedTask[]): number {
	return tasks.filter((t) => t.state.kind === 'queued').length;
}

export function runningCount(tasks: QueuedTask[]): number {
	return tasks.filter((t) => RUNNING.has(t.state.kind)).length;
}

/** Working folder of a space: its focused pane, any pane with a cwd, else its checkout. */
export function spaceCwd(view: SessionView, workspaceId: string): string | null {
	const panes = view.panes.filter((p) => p.workspaceId === workspaceId);
	const pane = panes.find((p) => p.focused && p.cwd) ?? panes.find((p) => p.cwd);
	return pane?.cwd ?? view.workspaces.find((w) => w.id === workspaceId)?.worktree?.checkoutPath ?? null;
}

export type QueueFormTarget = { session: string; cwd: string; spaceLabel: string };

/** Form target for "Tambahkan ke antrian…" on a space: that space's session and folder. */
export function formTarget(view: SessionView, workspaceId: string): QueueFormTarget | null {
	const cwd = spaceCwd(view, workspaceId);
	if (!cwd) return null;
	const label = view.workspaces.find((w) => w.id === workspaceId)?.label ?? '';
	return { session: view.name, cwd, spaceLabel: label };
}

export type QueueFormFields = { title: string; prompt: string; branch: string };

/** Spec from the form; the prompt is kept exactly as typed. */
export function specFromForm(
	target: QueueFormTarget,
	f: QueueFormFields
): { ok: true; spec: TaskSpec } | { ok: false; error: string } {
	if (!f.title.trim()) return { ok: false, error: 'Judul wajib diisi' };
	if (!f.prompt.trim()) return { ok: false, error: 'Prompt wajib diisi' };
	const branch = f.branch.trim();
	if (branch && (/\s/.test(branch) || branch.startsWith('-') || branch.includes('..')))
		return { ok: false, error: 'Nama branch tidak valid' };
	return {
		ok: true,
		spec: {
			title: f.title.trim(),
			prompt: f.prompt,
			session: target.session,
			cwd: target.cwd,
			branch: branch || null,
			agent: 'claude'
		}
	};
}

export type ThresholdLine = { mb: number; y: number; label: string };
export type ChartGeometry = { points: string; lines: ThresholdLine[]; maxMb: number };

export const CHART_WINDOW_MS = 10 * 60_000;

const gbLabel = (mb: number) => `${(mb / 1024).toFixed(1).replace('.', ',').replace(/,0$/, '')} GB`;

/** Polyline of the last 10 minutes of `(atMs, availMb)` plus the OK/TIGHT/LOW threshold
 * lines, in a `width` x `height` box (y grows downward). */
export function chartGeometry(
	history: [number, number][],
	nowMs: number,
	limits: Pick<Limits, 'okMb' | 'tightMb' | 'lowMb'>,
	width: number,
	height: number
): ChartGeometry {
	const from = nowMs - CHART_WINDOW_MS;
	const shown = history.filter(([t]) => t >= from && t <= nowMs);
	const peak = shown.reduce((m, [, mb]) => Math.max(m, mb), 0);
	const maxMb = Math.max(limits.okMb * 1.5, peak * 1.1, 1);
	const y = (mb: number) => Math.round((height - (Math.min(mb, maxMb) / maxMb) * height) * 10) / 10;
	const x = (t: number) => Math.round(((t - from) / CHART_WINDOW_MS) * width * 10) / 10;
	return {
		points: shown.map(([t, mb]) => `${x(t)},${y(mb)}`).join(' '),
		lines: [
			{ mb: limits.okMb, y: y(limits.okMb), label: `${gbLabel(limits.okMb)} · batas OK` },
			{ mb: limits.tightMb, y: y(limits.tightMb), label: `${gbLabel(limits.tightMb)} · batas TIGHT` },
			{ mb: limits.lowMb, y: y(limits.lowMb), label: `${gbLabel(limits.lowMb)} · batas LOW` }
		],
		maxMb
	};
}

const OTHER_HOLDER = 'dipakai sesi lain';

/** One line per gate slot in use for the queue panel, lowest slot first. The command is
 * shown only when its caller ran in the active session; another or unknown session reads
 * `dipakai sesi lain`. */
export function slotLines(list: SlotHolder[], activeSession: string | null): string[] {
	return slotRows(list, activeSession).map((r) => r.text);
}

export type SlotRow = { text: string; /** Another session that is known, to jump to. */ other: string | null };

export function slotRows(list: SlotHolder[], activeSession: string | null): SlotRow[] {
	return [...list]
		.sort((a, b) => a.gate.localeCompare(b.gate) || a.slot - b.slot)
		.map((s) => {
			const head = `${s.gate} · slot ${s.slot}`;
			if (s.holder === null) return { text: `${head} · pemegang tidak diketahui`, other: null };
			const mine = activeSession !== null && s.session === activeSession;
			return { text: `${head} · ${mine ? s.holder : OTHER_HOLDER}`, other: mine ? null : s.session };
		});
}

/** One line per lease for the queue panel. The pane shows only for the active session's leases. */
export function leaseRows(leases: LeaseInfo[], activeSession: string | null, nowMs: number): SlotRow[] {
	return leases.map((l) => {
		const what =
			l.kind === 'slot'
				? `${l.gate} slot ${l.slot}`
				: Object.entries(l.accounts)
						.map(([pool, account]) => `${pool}=${account}`)
						.join(', ');
		const mine = activeSession !== null && l.holder.session === activeSession;
		const left = `sisa ${Math.max(0, Math.ceil((l.expiresMs - nowMs) / 60_000))} mnt`;
		return {
			text: `${l.id} · ${what} · ${mine ? l.holder.pane : OTHER_HOLDER} · ${left}`,
			other: mine ? null : l.holder.session
		};
	});
}

export type ScopedRow = QueueRow & {
	/** Queued tasks of other sessions ahead of this one. */
	ahead: number;
};

export type OtherSummary = { running: number; queued: number; sessions: number };

export type ScopedQueue = {
	/** Rows of the active session only; positions and wait text are system-wide. */
	rows: ScopedRow[];
	other: OtherSummary;
	otherRunningText: string | null;
	otherQueuedText: string | null;
	/** Which other sessions the summary lines stand for, to jump to them. */
	otherRunningSessions: SessionCount[];
	otherQueuedSessions: SessionCount[];
};

/** `(2 dari sesi lain di depan)`, empty when none is ahead. */
export function aheadText(n: number): string {
	return n > 0 ? `(${n} dari sesi lain di depan)` : '';
}

/** The queue is system-wide: split it into the active session's rows and an anonymous
 * count of what other sessions run or wait for. Finished tasks of other sessions vanish. */
export function scopeQueue(
	tasks: QueuedTask[],
	activeSession: string | null,
	now = new Date(),
	maxActive?: number
): ScopedQueue {
	const own = (t: QueuedTask) => activeSession !== null && t.spec.session === activeSession;
	const queuedOrder = tasks.filter((t) => t.state.kind === 'queued');
	const rows: ScopedRow[] = [];
	for (const r of queueRows(tasks, now, maxActive)) {
		if (!own(r.task)) continue;
		const ahead =
			r.group === 'queued'
				? queuedOrder.slice(0, (r.position ?? 1) - 1).filter((t) => !own(t)).length
				: 0;
		rows.push({ ...r, ahead });
	}
	const others = tasks.filter((t) => !own(t));
	const running = others.filter((t) => RUNNING.has(t.state.kind));
	const queued = others.filter((t) => t.state.kind === 'queued');
	const sessions = new Set([...running, ...queued].map((t) => t.spec.session)).size;
	return {
		rows,
		other: { running: running.length, queued: queued.length, sessions },
		otherRunningText: running.length ? `${running.length} jalan dari sesi lain` : null,
		otherQueuedText: queued.length ? `${queued.length} dari sesi lain menunggu` : null,
		otherRunningSessions: countBySession(running.map((t) => t.spec), activeSession),
		otherQueuedSessions: countBySession(queued.map((t) => t.spec), activeSession)
	};
}

export type QueueBadge = {
	kind: 'badge' | 'count';
	text: string;
	/** Set for the `N sesi lain` state: the sessions it stands for. */
	sessions?: SessionCount[];
};

/** Sidebar "Antrian" badge: own counts first; otherwise a muted count of busy other sessions. */
export function queueBadge(tasks: QueuedTask[], activeSession: string | null): QueueBadge | null {
	const own = tasks.filter((t) => activeSession !== null && t.spec.session === activeSession);
	if (queuedCount(own) > 0) return { kind: 'badge', text: `${queuedCount(own)} antre` };
	if (runningCount(own) > 0) return { kind: 'count', text: `${runningCount(own)} jalan` };
	const sessions = countBySession(
		tasks.filter((t) => t.state.kind === 'queued' || RUNNING.has(t.state.kind)).map((t) => t.spec),
		activeSession
	);
	return sessions.length > 0 ? { kind: 'count', text: `${sessions.length} sesi lain`, sessions } : null;
}

export type LoadLine = { label: string; rssMb: number; /** On the `Sesi lain` line: the sessions summed. */ sessions?: SessionCount[] };

/** Memory per session for the panel: the active session by name, all others summed as one
 * `Sesi lain` line. */
export function loadLines(sessions: SessionLoad[], activeSession: string | null): LoadLine[] {
	const lines: LoadLine[] = [];
	const mine = sessions.find((x) => x.session === activeSession);
	if (mine) lines.push({ label: mine.session, rssMb: mine.rssMb });
	const rest = sessions.filter((x) => x.session !== activeSession);
	if (rest.length > 0)
		lines.push({
			label: 'Sesi lain',
			rssMb: rest.reduce((a, x) => a + x.rssMb, 0),
			sessions: rest.map((x) => ({ session: x.session })).sort((a, b) => a.session.localeCompare(b.session))
		});
	return lines;
}

/** Command palette entries (`PaletteCtx.extra`). */
export function queueCommands(
	paused: boolean,
	actions: { openPanel: () => void; openForm: () => void; setPaused: (paused: boolean) => void }
): PaletteItem[] {
	return [
		actionItem('queue.open', 'Buka antrian', actions.openPanel),
		actionItem('queue.add', 'Tambahkan ke antrian…', actions.openForm),
		paused
			? actionItem('queue.resume', 'Lanjutkan antrian', () => actions.setPaused(false))
			: actionItem('queue.pause', 'Jeda antrian', () => actions.setPaused(true))
	];
}

export const queue = writable<QueueFile>({ tasks: [], paused: false });
export const queuePanelOpen = writable(false);
/** Open "Tambahkan ke antrian…" form and its target space. */
export const queueForm = writable<QueueFormTarget | null>(null);

/** Opens the queue panel with the "Tambahkan ke antrian…" form for a space. False (panel
 * still opened) when the space has no folder to run in. */
export function openQueueForm(view: SessionView | null, workspaceId: string | null): boolean {
	queuePanelOpen.set(true);
	const target = view && workspaceId ? formTarget(view, workspaceId) : null;
	queueForm.set(target);
	return target !== null;
}
