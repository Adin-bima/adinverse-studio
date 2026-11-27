import { describe, expect, it } from 'vitest';
import { aboutLines, engineVersion, HERDR_URL } from './about';

describe('aboutLines', () => {
	it('shows app and engine versions', () => {
		expect(aboutLines('0.4.0-alpha.1', '0.8.0')).toEqual(['Adinverse Studio 0.4.0-alpha.1', 'Engine: herdr 0.8.0']);
	});
	it('omits the engine version without a session', () => {
		expect(aboutLines('0.4.0-alpha.1', null)[1]).toBe('Engine: herdr');
	});
	it('links to herdr.dev', () => {
		expect(HERDR_URL).toBe('https://herdr.dev');
	});
});

describe('engineVersion', () => {
	it('reads the active session view', () => {
		expect(engineVersion({ a: { version: '0.8.0' } }, 'a')).toBe('0.8.0');
	});
	it('is null without active session or version', () => {
		expect(engineVersion({ a: { version: '0.8.0' } }, null)).toBeNull();
		expect(engineVersion({ a: { version: null } }, 'a')).toBeNull();
		expect(engineVersion({}, 'x')).toBeNull();
	});
});
