import { expect, test } from 'vitest';
import { Lru } from './lru';

test('evicts the least recently used entry past the entry cap', () => {
	const c = new Lru<string, number>({ maxEntries: 2 });
	c.set('a', 1);
	c.set('b', 2);
	expect(c.get('a')).toBe(1); // a is now the newest
	c.set('c', 3);
	expect(c.get('b')).toBeUndefined();
	expect(c.get('a')).toBe(1);
	expect(c.get('c')).toBe(3);
	expect(c.size).toBe(2);
});

test('evicts by total weight', () => {
	const c = new Lru<string, string>({ maxEntries: 100, maxWeight: 10, weigh: (k, v) => k.length + v.length });
	c.set('a', 'xxxx'); // 5
	c.set('b', 'xxxx'); // 10
	expect(c.weight).toBe(10);
	c.set('c', 'xx'); // 13 -> drop a
	expect(c.get('a')).toBeUndefined();
	expect(c.weight).toBe(8);
});

test('an entry heavier than the whole budget is not kept', () => {
	const c = new Lru<string, string>({ maxEntries: 10, maxWeight: 4, weigh: (_k, v) => v.length });
	c.set('a', 'xx');
	c.set('big', 'xxxxxxxx');
	expect(c.get('big')).toBeUndefined();
	expect(c.get('a')).toBe('xx');
});

test('replacing a key updates the weight and delete removes it', () => {
	const c = new Lru<string, string>({ maxEntries: 10, maxWeight: 100, weigh: (_k, v) => v.length });
	c.set('a', 'xxx');
	c.set('a', 'x');
	expect(c.weight).toBe(1);
	c.delete('a');
	expect(c.weight).toBe(0);
	expect(c.size).toBe(0);
});

test('peek does not refresh recency', () => {
	const c = new Lru<string, number>({ maxEntries: 2 });
	c.set('a', 1);
	c.set('b', 2);
	expect(c.peek('a')).toBe(1);
	c.set('c', 3);
	expect(c.get('a')).toBeUndefined();
});
