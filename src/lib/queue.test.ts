import { describe, expect, test } from 'vitest';
import {
	chartGeometry,
	elapsedText,
	formTarget,
	needsClose,
	openQueueForm,
	queueCommands,
	queueForm,
	queuePanelOpen,
	headWaitText,
	queueRows,
	queuedCount,
	runningCount,
	slotLines,
	specFromForm,
	type QueuedTask,
	type TaskState
} from './queue';
import { get } from 'svelte/store';
import type { SessionView } from './types';

const LONG =
	'judul tugas yang sangat panjang supaya panel harus membungkus teksnya ke beberapa baris tanpa memotong satu kata pun di tengah';

let seq = 0;
function task(state: TaskState, over: Partial<QueuedTask> = {}): QueuedTask {
	seq += 1;
	return {
		id: `t${seq}`,
		spec: {
			title: `task ${seq}`,
			prompt: 'balas OK',
			session: 'hs-test',
			cwd: '/home/u/proyek',
			branch: null,
			agent: 'claude'
		},
		state,
		created: '2026-11-27T09:00:00+07:00',
		launched: null,
		finished: null,
		workspaceId: null,
		paneId: null,
		seenWorking: false,
		...over
	};
}

describe('queueRows', () => {
	test('queue rows order: active, queued, done; titles untouched', () => {
		const done = task({ kind: 'done' }, { finished: '2026-11-27T10:00:00+07:00' });
		const failed = task({ kind: 'failed', message: 'session x tidak jalan' }, { finished: '2026-11-27T11:00:00+07:00' });
		const q1 = task({ kind: 'queued' });
		const longOne = task({ kind: 'queued' });
		longOne.spec.title = LONG;
		const active = task({ kind: 'active' }, { launched: '2026-11-27T09:30:00+07:00' });
		const launching = task({ kind: 'launching' }, { launched: '2026-11-27T09:40:00+07:00' });
		const rows = queueRows([done, q1, active, failed, longOne, launching], new Date('2026-11-27T09:48:00+07:00'));
		expect(rows.map((r) => r.task.id)).toEqual([active.id, launching.id, q1.id, longOne.id, failed.id, done.id]);
		expect(rows.map((r) => r.group)).toEqual(['running', 'running', 'queued', 'queued', 'finished', 'finished']);
		expect(rows.map((r) => r.position)).toEqual([null, null, 1, 2, null, null]);
		expect(rows[3].task.spec.title).toBe(LONG);
		expect(rows[0].status).toBe('18 m');
		expect(rows[1].status).toBe('meluncur');
		expect(rows[2].status).toBe('antre');
		expect(rows[4].status).toBe('gagal: session x tidak jalan');
		expect(rows[2].place).toBe('hs-test › proyek');
		expect(queuedCount(rows.map((r) => r.task))).toBe(2);
		expect(runningCount(rows.map((r) => r.task))).toBe(2);
	});

	test('queue head shows the silent slot wait', () => {
		const a = task({ kind: 'active' });
		const b = task({ kind: 'launching' });
		const q1 = task({ kind: 'queued' });
		const q2 = task({ kind: 'queued' });
		const rows = queueRows([a, b, q1, q2], new Date(), 2);
		expect(rows[2].status).toBe('menunggu slot 2/2');
		expect(rows[3].status).toBe('antre');
		// A free slot, or a paused queue (no limit passed): plain queued.
		expect(queueRows([a, q1], new Date(), 2)[1].status).toBe('antre');
		expect(queueRows([a, b, q1], new Date())[2].status).toBe('antre');
		expect(headWaitText([a, b], 2)).toBe('menunggu slot 2/2');
		expect(headWaitText([a], 2)).toBeNull();
	});

	test('worktree tasks show their branch', () => {
		const t = task({ kind: 'queued' });
		t.spec.branch = 'fix/judul-tugas-42';
		expect(queueRows([t])[0].place).toBe('worktree baru · fix/judul-tugas-42');
	});

	test('elapsed text', () => {
		const now = new Date('2026-11-27T12:00:00+07:00');
		expect(elapsedText('2026-11-27T11:59:30+07:00', now)).toBe('baru');
		expect(elapsedText('2026-11-27T10:55:00+07:00', now)).toBe('1 j 5 m');
		expect(elapsedText(null, now)).toBe('baru');
	});
});

describe('form', () => {
	const view = {
		name: 'hs-test',
		workspaces: [{ id: 'w1', label: 'proyek', worktree: null }],
		panes: [
			{ id: 'w1:p1', workspaceId: 'w1', focused: false, cwd: '/a' },
			{ id: 'w1:p2', workspaceId: 'w1', focused: true, cwd: '/b' }
		]
	} as unknown as SessionView;

	test('target is the space session and folder', () => {
		expect(formTarget(view, 'w1')).toEqual({ session: 'hs-test', cwd: '/b', spaceLabel: 'proyek' });
		expect(formTarget(view, 'w9')).toBeNull();
	});

	test('opening the form from a menu or the palette fills the space', () => {
		queuePanelOpen.set(false);
		expect(openQueueForm(view, 'w1')).toBe(true);
		expect(get(queuePanelOpen)).toBe(true);
		expect(get(queueForm)).toEqual({ session: 'hs-test', cwd: '/b', spaceLabel: 'proyek' });
		expect(openQueueForm(view, 'w9')).toBe(false);
		expect(get(queueForm)).toBeNull();
		expect(openQueueForm(null, null)).toBe(false);
	});

	test('spec keeps the prompt exactly and checks fields', () => {
		const target = { session: 'hs-test', cwd: '/b', spaceLabel: 'proyek' };
		const r = specFromForm(target, { title: ' judul tugas ', prompt: '  isi $(x)\n', branch: ' ' });
		expect(r).toEqual({
			ok: true,
			spec: { title: 'judul tugas', prompt: '  isi $(x)\n', session: 'hs-test', cwd: '/b', branch: null, agent: 'claude' }
		});
		expect(specFromForm(target, { title: '', prompt: 'p', branch: '' })).toEqual({ ok: false, error: 'Judul wajib diisi' });
		expect(specFromForm(target, { title: 't', prompt: ' ', branch: '' })).toEqual({ ok: false, error: 'Prompt wajib diisi' });
		expect(specFromForm(target, { title: 't', prompt: 'p', branch: '--force' })).toEqual({
			ok: false,
			error: 'Nama branch tidak valid'
		});
	});
});

describe('chart', () => {
	const limits = { okMb: 8192, tightMb: 6144, lowMb: 4096 };

	test('last 10 minutes only, thresholds labelled in text', () => {
		const now = 1_000_000;
		const g = chartGeometry(
			[
				[now - 700_000, 9000],
				[now - 600_000, 12288],
				[now, 6144]
			],
			now,
			limits,
			600,
			90
		);
		expect(g.maxMb).toBeCloseTo(13516.8);
		expect(g.points.split(' ')).toHaveLength(2);
		expect(g.points.startsWith('0,')).toBe(true);
		expect(g.points.endsWith(`600,${g.lines[1].y}`)).toBe(true);
		expect(g.lines.map((l) => l.label)).toEqual(['8 GB · batas OK', '6 GB · batas TIGHT', '4 GB · batas LOW']);
		expect(g.lines[0].y).toBeLessThan(g.lines[1].y);
	});

	test('empty history has no points', () => {
		expect(chartGeometry([], 5, limits, 100, 50).points).toBe('');
	});
});

test('never-ready agents are offered a close', () => {
	expect(needsClose(task({ kind: 'active' }, { agentReady: false }))).toBe(true);
	expect(needsClose(task({ kind: 'active' }, { agentReady: true }))).toBe(false);
	expect(needsClose(task({ kind: 'active' }, { seenWorking: true }))).toBe(false);
	expect(needsClose(task({ kind: 'queued' }))).toBe(false);
});

test('palette commands follow the pause state', () => {
	const calls: string[] = [];
	const actions = {
		openPanel: () => calls.push('open'),
		openForm: () => calls.push('form'),
		setPaused: (p: boolean) => calls.push(`paused=${p}`)
	};
	const running = queueCommands(false, actions);
	expect(running.map((c) => c.title)).toEqual(['Buka antrian', 'Tambahkan ke antrian…', 'Jeda antrian']);
	expect(running.every((c) => c.kind === 'action' && c.id.startsWith('action:queue.'))).toBe(true);
	running[2].run();
	const paused = queueCommands(true, actions);
	expect(paused[2].title).toBe('Lanjutkan antrian');
	paused[2].run();
	expect(calls).toEqual(['paused=true', 'paused=false']);
});

test('slot lines name the holder or say it is unknown', () => {
	expect(
		slotLines([
			{ gate: 'heavy', slot: 2, holder: null, session: null },
			{ gate: 'heavy', slot: 1, holder: 'dipegang: sccache --start-server (pid 42), proses induk sudah selesai', session: 's1' }
		], 's1')
	).toEqual([
		'heavy · slot 1 · dipegang: sccache --start-server (pid 42), proses induk sudah selesai',
		'heavy · slot 2 · pemegang tidak diketahui'
	]);
	expect(slotLines([])).toEqual([]);
});
