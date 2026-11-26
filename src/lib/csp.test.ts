import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';

const conf = JSON.parse(readFileSync(new URL('../../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));

function directives(csp: string): Record<string, string[]> {
	return Object.fromEntries(
		csp
			.split(';')
			.map((d) => d.trim().split(/\s+/))
			.filter((d) => d[0])
			.map(([name, ...src]) => [name, src])
	);
}

test('release CSP: scripts only from the app, no eval, no remote sources', () => {
	const d = directives(conf.app.security.csp);
	expect(d['default-src']).toEqual(["'self'"]);
	expect(d['script-src']).toEqual(["'self'"]);
	expect(d['style-src']).toEqual(["'self'", "'unsafe-inline'"]);
	expect(d['connect-src']).toEqual(['ipc:', 'http://ipc.localhost']);
	const all = Object.values(d).flat();
	expect(all).not.toContain("'unsafe-eval'");
	expect(all.filter((s) => /^(https?:|wss?:)/.test(s) && !s.endsWith('.localhost'))).toEqual([]);
	expect(all).not.toContain('blob:');
});

test('inline styles stay allowed: Tauri adds no style nonce that would void unsafe-inline', () => {
	expect(conf.app.security.dangerousDisableAssetCspModification).toEqual(['style-src']);
});

test('dev CSP differs only by the dev server connection', () => {
	const rel = directives(conf.app.security.csp);
	const dev = directives(conf.app.security.devCsp);
	expect({ ...dev, 'connect-src': rel['connect-src'] }).toEqual(rel);
	expect(dev['connect-src']).toContain('ws://localhost:1420');
});
