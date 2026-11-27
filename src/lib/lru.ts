/** A Map bounded by entry count and, optionally, by a total weight (e.g. string length). */
export class Lru<K, V> {
	private map = new Map<K, { v: V; w: number }>();
	private total = 0;
	private readonly maxEntries: number;
	private readonly maxWeight: number;
	private readonly weigh: (k: K, v: V) => number;

	constructor(o: { maxEntries: number; maxWeight?: number; weigh?: (k: K, v: V) => number }) {
		this.maxEntries = o.maxEntries;
		this.maxWeight = o.maxWeight ?? Infinity;
		this.weigh = o.weigh ?? (() => 0);
	}

	get size() {
		return this.map.size;
	}
	get weight() {
		return this.total;
	}

	get(k: K): V | undefined {
		const e = this.map.get(k);
		if (!e) return undefined;
		this.map.delete(k);
		this.map.set(k, e);
		return e.v;
	}

	peek(k: K): V | undefined {
		return this.map.get(k)?.v;
	}

	set(k: K, v: V) {
		this.delete(k);
		const w = this.weigh(k, v);
		if (w > this.maxWeight) return;
		this.map.set(k, { v, w });
		this.total += w;
		for (const [old, e] of this.map) {
			if (this.map.size <= this.maxEntries && this.total <= this.maxWeight) break;
			this.map.delete(old);
			this.total -= e.w;
		}
	}

	delete(k: K) {
		const e = this.map.get(k);
		if (!e) return;
		this.map.delete(k);
		this.total -= e.w;
	}

	clear() {
		this.map.clear();
		this.total = 0;
	}
}
