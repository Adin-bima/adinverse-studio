import { describe, expect, test } from 'vitest';
import {
	aheadText,
	loadLines,
	queueBadge,
	scopeQueue,
	slotLines,
	slotRows,
	type QueuedTask,
	type TaskState
} from './queue';

let seq = 0;
function task(session: string, state: TaskState, over: Partial<QueuedTask> = {}): QueuedTask {
	seq += 1;
	return {
		id: `t${seq}`,
		spec: {
			title: `judul-${session}-${seq}`,
			prompt: `prompt-${session}-${seq}`,
			session,
			cwd: `/work/${session}-dir`,
			branch: null,
			agent: 'claude'
		},
		state,
		created: '2026-11-27T09:00:00+07:00',
		launched: state.kind === 'queued' ? null : '2026-11-27T09:00:00+07:00',
		finished: state.kind === 'done' ? '2026-11-27T10:00:00+07:00' : null,
		workspaceId: null,
		paneId: null,
		seenWorking: false,
		...over
	};
}

const NOW = new Date('2026-11-27T09:10:00+07:00');

describe('scopeQueue', () => {
	test('splits own and other, counts other per group, hides other finished', () => {
		const tasks = [
			task('s1', { kind: 'active' }),
			task('s2', { kind: 'active' }),
			task('s2', { kind: 'launching' }),
			task('s2', { kind: 'queued' }),
			task('s3', { kind: 'queued' }),
			task('s1', { kind: 'queued' }),
			task('s2', { kind: 'done' }),
			task('s1', { kind: 'done' })
		];
		const r = scopeQueue(tasks, 's1', NOW);
		expect(r.rows.filter((x) => x.group === 'running')).toHaveLength(1);
		expect(r.rows.filter((x) => x.group === 'queued')).toHaveLength(1);
		expect(r.rows.filter((x) => x.group === 'finished')).toHaveLength(1);
		expect(r.rows.every((x) => x.task.spec.session === 's1')).toBe(true);
		expect(r.other).toEqual({ running: 2, queued: 2, sessions: 2 });
		expect(r.otherRunningText).toBe('2 jalan dari sesi lain');
		expect(r.otherQueuedText).toBe('2 dari sesi lain menunggu');
		expect(r.otherRunningSessions).toEqual([{ session: 's2', count: 2 }]);
		expect(r.otherQueuedSessions).toEqual([
			{ session: 's2', count: 1 },
			{ session: 's3', count: 1 }
		]);
	});

	test('own queued task keeps its global position and counts other tasks ahead', () => {
		const tasks = [
			task('s2', { kind: 'queued' }),
			task('s3', { kind: 'queued' }),
			task('s1', { kind: 'queued' }),
			task('s2', { kind: 'queued' }),
			task('s1', { kind: 'queued' })
		];
		const q = scopeQueue(tasks, 's1', NOW).rows.filter((x) => x.group === 'queued');
		expect(q.map((x) => [x.position, x.ahead])).toEqual([
			[3, 2],
			[5, 3]
		]);
		expect(aheadText(2)).toBe('(2 dari sesi lain di depan)');
		expect(aheadText(0)).toBe('');
	});

	test('head wait still counts every running task', () => {
		const tasks = [
			task('s2', { kind: 'active' }),
			task('s3', { kind: 'active' }),
			task('s1', { kind: 'queued' })
		];
		const q = scopeQueue(tasks, 's1', NOW, 2).rows.find((x) => x.group === 'queued')!;
		expect(q.status).toBe('menunggu slot 2/2');
	});

	test('no active session: everything is other, no row', () => {
		const tasks = [task('s1', { kind: 'active' }), task('s2', { kind: 'queued' }), task('s1', { kind: 'done' })];
		const r = scopeQueue(tasks, null, NOW);
		expect(r.rows).toEqual([]);
		expect(r.other).toEqual({ running: 1, queued: 1, sessions: 2 });
	});

	test('no other tasks: no summary text', () => {
		const r = scopeQueue([task('s1', { kind: 'queued' })], 's1', NOW);
		expect(r.otherRunningText).toBeNull();
		expect(r.otherQueuedText).toBeNull();
	});
});

describe('queueBadge', () => {
	test('own counts as before', () => {
		expect(queueBadge([task('s1', { kind: 'queued' }), task('s2', { kind: 'queued' })], 's1')).toEqual({
			kind: 'badge',
			text: '1 antre'
		});
		expect(queueBadge([task('s1', { kind: 'active' })], 's1')).toEqual({ kind: 'count', text: '1 jalan' });
	});
	test('only other sessions busy: muted N sesi lain', () => {
		const t = [task('s2', { kind: 'queued' }), task('s2', { kind: 'active' }), task('s3', { kind: 'active' })];
		const sessions = [
			{ session: 's2', count: 2 },
			{ session: 's3', count: 1 }
		];
		expect(queueBadge(t, 's1')).toEqual({ kind: 'count', text: '2 sesi lain', sessions });
		expect(queueBadge(t, null)?.text).toBe('2 sesi lain');
	});
	test('nothing queued or running: no badge', () => {
		expect(queueBadge([task('s2', { kind: 'done' })], 's1')).toBeNull();
	});
});

describe('loadLines', () => {
	test('active session by name, the rest summed as Sesi lain, no other name', () => {
		const lines = loadLines(
			[
				{ session: 's1', rssMb: 1000, panesCounted: 1 },
				{ session: 'rahasia', rssMb: 2000, panesCounted: 2 },
				{ session: 's3', rssMb: 500, panesCounted: 1 }
			],
			's1'
		);
		expect(lines).toEqual([
			{ label: 's1', rssMb: 1000 },
			{ label: 'Sesi lain', rssMb: 2500, sessions: [{ session: 'rahasia' }, { session: 's3' }] }
		]);
	});
	test('no active session: one aggregate line', () => {
		expect(loadLines([{ session: 'a', rssMb: 1, panesCounted: 1 }], null)).toEqual([
			{ label: 'Sesi lain', rssMb: 1, sessions: [{ session: 'a' }] }
		]);
	});
	test('only active: no aggregate line', () => {
		expect(loadLines([{ session: 's1', rssMb: 1, panesCounted: 1 }], 's1')).toEqual([{ label: 's1', rssMb: 1 }]);
	});
});

describe('slotLines scoped', () => {
	const held = [
		{ slot: 1, holder: 'dipegang: cargo build (pid 4)', session: 's2' },
		{ slot: 2, holder: 'dipegang: cargo test (pid 5)', session: 's1' },
		{ slot: 3, holder: 'dipegang: sccache (pid 6)', session: null }
	];
	test('command shown only for the active session; other and unknown are censored', () => {
		expect(slotLines(held, 's1')).toEqual([
			'Slot 1 · dipakai sesi lain',
			'Slot 2 · dipegang: cargo test (pid 5)',
			'Slot 3 · dipakai sesi lain'
		]);
	});
	test('no active session censors everything held; free-form unknown holder stays unknown', () => {
		expect(slotLines(held, null).every((l) => l.endsWith('dipakai sesi lain'))).toBe(true);
		expect(slotLines([{ slot: 1, holder: null, session: null }], 's1')).toEqual([
			'Slot 1 · pemegang tidak diketahui'
		]);
	});
	test('slotRows: only a known other session is a jump target', () => {
		expect(slotRows(held, 's1').map((r) => r.other)).toEqual(['s2', null, null]);
		expect(slotRows(held, null).map((r) => r.other)).toEqual(['s2', 's1', null]);
	});
});
