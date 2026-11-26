import { describe, expect, test } from 'vitest';
import { gb, memoryLabel, memoryTooltip, type MemorySample } from './memory';

const sample = (over: Partial<MemorySample> = {}): MemorySample => ({
	atMs: 1,
	availMb: 5222,
	totalMb: 16384,
	swapFreeMb: 2048,
	level: 'LOW',
	sessions: [],
	...over
});

describe('memory text', () => {
	test('gb uses a decimal comma', () => {
		expect(gb(5222)).toBe('5,1');
		expect(gb(8192)).toBe('8,0');
	});

	test('label shows level, critical adds text', () => {
		expect(memoryLabel(sample())).toBe('5,1 GB · LOW');
		expect(memoryLabel(sample({ level: 'CRITICAL', availMb: 2048 }))).toBe(
			'2,0 GB · CRITICAL · memori kritis'
		);
	});

	test('tooltip lists session load', () => {
		const t = memoryTooltip(
			sample({ sessions: [{ session: 'kerja', rssMb: 3072, panesCounted: 2 }] })
		);
		expect(t).toContain('RAM tersedia 5,1 GB · swap kosong 2,0 GB');
		expect(t).toContain('kerja: 3,0 GB (2 pane aktif)');
	});
});
