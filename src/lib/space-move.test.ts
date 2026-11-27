import { describe, expect, test } from 'vitest';
import { planMove } from './space-move';

// Server order: group members m (main), a, b, c, d interleaved with another group's x, y.
const global = ['m', 'a', 'x', 'b', 'c', 'y', 'd'];
const members = ['a', 'b', 'c', 'd'];

describe('planMove block', () => {
	test('top: before the first staying member, ids in server order', () => {
		expect(planMove(global, members, ['d', 'b'], { kind: 'top' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['b', 'd'], before_workspace_id: 'a' }
		});
	});
	test('bottom: before the server item after the last staying member', () => {
		expect(planMove([...global, 'z'], members, ['a', 'b'], { kind: 'bottom' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'b'], before_workspace_id: 'z' }
		});
		// Last staying member is last on the server: null = end.
		expect(planMove(global, members, ['a', 'b'], { kind: 'bottom' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'b'], before_workspace_id: null }
		});
	});
	test('up / down one step', () => {
		expect(planMove(global, members, ['c', 'd'], { kind: 'up' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['c', 'd'], before_workspace_id: 'b' }
		});
		expect(planMove(global, members, ['a', 'b'], { kind: 'down' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['a', 'b'], before_workspace_id: 'y' }
		});
	});
	test('before a chosen member', () => {
		expect(planMove(global, members, ['c', 'd'], { kind: 'before', id: 'a' })).toEqual({
			method: 'workspace.move_block',
			params: { workspace_ids: ['c', 'd'], before_workspace_id: 'a' }
		});
	});
});

describe('planMove no-ops and invalid targets', () => {
	test('already at the edge', () => {
		expect(planMove(global, members, ['a', 'b'], { kind: 'top' })).toBeNull();
		expect(planMove(global, members, ['a', 'b'], { kind: 'up' })).toBeNull();
		expect(planMove(global, members, ['c', 'd'], { kind: 'down' })).toBeNull();
	});
	test('main checkout, selected targets and other groups are not targets', () => {
		expect(planMove(global, members, ['b'], { kind: 'before', id: 'm' })).toBeNull();
		expect(planMove(global, members, ['b', 'c'], { kind: 'before', id: 'c' })).toBeNull();
		expect(planMove(global, members, ['b'], { kind: 'before', id: 'x' })).toBeNull();
	});
	test('main alone or everything selected moves nothing', () => {
		expect(planMove(global, members, ['m'], { kind: 'top' })).toBeNull();
		expect(planMove(global, members, members, { kind: 'bottom' })).toBeNull();
	});
});

describe('planMove single item', () => {
	test('uses workspace.move with the slot in the current server order', () => {
		// d up: in front of c, which is at 4 now.
		expect(planMove(global, members, ['d'], { kind: 'up' })).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'd', insert_index: 4 }
		});
		// a down: after b = in front of c, at 4 with a still in the list.
		expect(planMove(global, members, ['a'], { kind: 'down' })).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'a', insert_index: 4 }
		});
		// c top: in front of a → 1 (main stays 0).
		expect(planMove(global, members, ['c'], { kind: 'top' })).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'c', insert_index: 1 }
		});
		// b bottom: the last staying member d is last → end = list length.
		expect(planMove(global, members, ['b'], { kind: 'bottom' })).toEqual({
			method: 'workspace.move',
			params: { workspace_id: 'b', insert_index: 7 }
		});
	});

	// Results measured on a live herdr: insert_index is the slot before removal.
	const abcd = ['A', 'B', 'C', 'D'];
	const apply = (list: string[], id: string, index: number) => {
		const out = [...list];
		const target = out[index];
		out.splice(out.indexOf(id), 1);
		const at = target === undefined ? out.length : out.indexOf(target);
		out.splice(at, 0, id);
		return out.join('');
	};
	test.each([
		['A', { kind: 'before', id: 'C' } as const, 2, 'BACD'],
		['A', { kind: 'before', id: 'D' } as const, 3, 'BCAD'],
		['A', { kind: 'bottom' } as const, 4, 'BCDA'],
		['D', { kind: 'top' } as const, 0, 'DABC'],
		['D', { kind: 'before', id: 'C' } as const, 2, 'ABDC']
	])('%s → %s gives index %i (%s)', (id, where, index, result) => {
		const plan = planMove(abcd, abcd, [id], where);
		expect(plan).toEqual({ method: 'workspace.move', params: { workspace_id: id, insert_index: index } });
		expect(apply(abcd, id, index)).toBe(result);
	});
});
