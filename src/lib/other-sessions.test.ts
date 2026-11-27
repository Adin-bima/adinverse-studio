import { expect, test } from 'vitest';
import { countBySession, existingSessions, sessionPickMenu } from './other-sessions';

test('countBySession skips the active session and sorts by name', () => {
	const items = [{ session: 'b' }, { session: 'a' }, { session: 'b' }, { session: 's1' }];
	expect(countBySession(items, 's1')).toEqual([
		{ session: 'a', count: 1 },
		{ session: 'b', count: 2 }
	]);
	expect(countBySession(items, null)).toHaveLength(3);
	expect(countBySession([], 's1')).toEqual([]);
});

test('sessionPickMenu labels sessions with their count when known', () => {
	expect(sessionPickMenu([{ session: 'a', count: 2 }, { session: 'b' }]).items).toEqual([
		{ id: 'a', label: 'a · 2' },
		{ id: 'b', label: 'b' }
	]);
});

test('existingSessions drops names herdr does not list', () => {
	const list = [{ session: 'a', count: 1 }, { session: 'gone' }];
	expect(existingSessions(list, ['a', 'b'])).toEqual([{ session: 'a', count: 1 }]);
	expect(existingSessions(list, [])).toEqual([]);
});
