import { expect, test } from 'vitest';
import { buildMention, isMentionKey, mentionRef, tableMentionRef, popoverKey, ENTER_KEY, fence, includeTooLarge, INCLUDE_MAX_BYTES, formatRef, hasControl, mentionPolicy, sanitize, sendPlan, shellQuote } from './mention';

const AGENT = mentionPolicy({ agent: 'claude' });
const SHELL = mentionPolicy({ agent: null });

test('reference formats', () => {
	expect(formatRef('src/lib/grouping.ts', [42, 46], 'path')).toBe('src/lib/grouping.ts:42-46');
	expect(formatRef('src/a.ts', [7, 7], 'path')).toBe('src/a.ts:7');
	expect(formatRef('docs', null, 'path')).toBe('docs');
	expect(formatRef('src/a.ts', [1, 3], 'at')).toBe('@src/a.ts#L1-3');
	expect(formatRef('src/a.ts', [4, 4], 'at')).toBe('@src/a.ts#L4');
	expect(formatRef('src/a.ts', null, 'at')).toBe('@src/a.ts');
});

test('enter submits only with detail; include lines is bracketed', () => {
	expect(buildMention({ ref: 'a.ts:1', detail: '', include: null, mode: 'send', policy: AGENT })).toEqual({
		text: 'a.ts:1',
		bracketed: false,
		submit: false
	});
	const o = buildMention({ ref: 'a.ts:1-2', detail: 'kenapa ini?', include: { lang: 'ts', text: 'x\ny' }, mode: 'send', policy: AGENT });
	expect(o.bracketed).toBe(true);
	expect(o.submit).toBe(true);
	expect(o.text).toBe('a.ts:1-2\n```ts\nx\ny\n```\nkenapa ini?');
	expect(buildMention({ ref: 'a.ts:3', detail: 'cek', include: null, mode: 'send', policy: AGENT }).text).toBe('a.ts:3 cek');
	expect(buildMention({ ref: 'a', detail: 'x', include: null, mode: 'insert', policy: AGENT }).submit).toBe(false);
	expect(buildMention({ ref: 'a', detail: '  ', include: null, mode: 'send', policy: AGENT }).submit).toBe(false);
});

test('send plan wraps bracketed paste then enter', () => {
	const p = sendPlan({ text: 'a\nb', bracketed: true, submit: true });
	expect(p.map((s) => s.method)).toEqual(['pane.send_text', 'pane.send_keys']);
	expect(p[0].params('p1')).toEqual({ pane_id: 'p1', text: '\x1b[200~a\nb\x1b[201~' });
	expect(p[1].params('p1')).toEqual({ pane_id: 'p1', keys: ['enter'] });
	const q = sendPlan({ text: 'a.ts:1', bracketed: false, submit: false });
	expect(q.map((s) => s.method)).toEqual(['pane.send_text']);
	expect(q[0].params('p1')).toEqual({ pane_id: 'p1', text: 'a.ts:1' });
});

test('fence grows past inner backticks', () => {
	expect(fence('md', 'x\n```\ny')).toMatch(/^````md\n/);
	expect(fence('ts', 'x')).toBe('```ts\nx\n```');
});

const sent = (o: ReturnType<typeof buildMention>) => (sendPlan(o)[0].params('p') as { text: string }).text;

test('hostile file name with CR and a command is bracketed, never plain', () => {
	const o = buildMention({ ref: 'a\rrm -rf ~\r', detail: '', include: null, mode: 'insert', policy: AGENT });
	expect(o.bracketed).toBe(true);
	expect(o.text).not.toContain('\r');
	expect(sent(o)).toBe('\x1b[200~a\nrm -rf ~\n\x1b[201~');
	const plain = sendPlan({ text: 'x\ry', bracketed: false, submit: false })[0].params('p') as { text: string };
	expect(plain.text).toBe('\x1b[200~x\ny\x1b[201~');
});

test('paste terminator in content cannot end the paste early', () => {
	const o = buildMention({
		ref: 'a.ts:1',
		detail: '',
		include: { lang: 'ts', text: 'x\x1b[201~rm -rf ~\n\x1b[200~\x1b[20\x1b[201~1~' },
		mode: 'insert',
		policy: AGENT
	});
	const t = sent(o);
	expect(t.slice(6, -6)).not.toMatch(/\x1b/);
	expect(t.match(/\x1b\[201~/g)).toHaveLength(1);
	expect(t.endsWith('\x1b[201~')).toBe(true);
});

test('escape sequences and C0 bytes are stripped, newline and tab kept', () => {
	expect(sanitize('a\x1b[31mb\x07\x00c\x7fd\te\nf\x9bg')).toBe('a[31mbcd\te\nfg');
	expect(sanitize('a\r\nb\rc')).toBe('a\nb\nc');
	const o = buildMention({ ref: 'r\x1b]0;x\x07', detail: 'd\x03', include: null, mode: 'send', policy: AGENT });
	expect(o.text).toBe(']0;x d'.replace(']0;x', 'r]0;x'));
	expect(hasControl('a\nb')).toBe(true);
	expect(hasControl('a b.ts')).toBe(false);
});

test('detail is trimmed and sanitized', () => {
	expect(buildMention({ ref: 'a', detail: '  hai\x1b  ', include: null, mode: 'send', policy: AGENT })).toEqual({ text: 'a hai', bracketed: false, submit: true });
});

test('shell quoting', () => {
	expect(shellQuote('src/a-b.ts', false)).toBe('src/a-b.ts');
	expect(shellQuote("it's here.ts", false)).toBe("'it'\\''s here.ts'");
	expect(shellQuote('$(x) `y`', false)).toBe("'$(x) `y`'");
	expect(shellQuote('a b\\c.ts', true)).toBe("'a b\\c.ts'");
	expect(shellQuote("it's.ts", true)).toBe("'it''s.ts'");
	expect(shellQuote('$env:X', true)).toBe("'$env:X'");
	expect(shellQuote('$(x) `y`', true)).toBe("'$(x) `y`'");
	for (const c of ['&', '|', '<', '>', '^', '%', '!']) expect(shellQuote(`a${c}b`, true)).toBeNull();
	expect(shellQuote('a"b', true)).toBe("'a\"b'");
	expect(shellQuote('src\\a.ts', true)).toBe('src\\a.ts');
	expect(shellQuote('a\u2019b', true)).toBeNull();
	expect(shellQuote('a\x07b', true)).toBeNull();
});

test('tab in single-line text becomes a space', () => {
	expect(buildMention({ ref: 'a.ts:1', detail: 'x\ty', include: null, mode: 'send', policy: AGENT }).text).toBe('a.ts:1 x y');
	expect(sent({ text: 'a\tb', bracketed: false, submit: false })).toBe('a b');
	expect(sent({ text: 'a\tb\nc', bracketed: true, submit: false })).toBe('\x1b[200~a\tb\nc\x1b[201~');
});

test('include over 64 KB is dropped, ref and detail still go', () => {
	const big = 'x'.repeat(INCLUDE_MAX_BYTES + 1);
	expect(includeTooLarge(big)).toBe(true);
	expect(includeTooLarge('x'.repeat(INCLUDE_MAX_BYTES))).toBe(false);
	expect(includeTooLarge('\u00e9'.repeat(INCLUDE_MAX_BYTES / 2 + 1))).toBe(true);
	const o = buildMention({ ref: 'a.ts:1-9', detail: 'cek', include: { lang: 'ts', text: big }, mode: 'send', policy: AGENT });
	expect(o.text).toBe('a.ts:1-9 cek');
	expect(o.bracketed).toBe(false);
});

test('enter key is only the constant and only with submit', () => {
	const steps = sendPlan({ text: 'a', bracketed: false, submit: true });
	expect(steps[1].params('p')).toEqual({ pane_id: 'p', keys: [ENTER_KEY] });
	expect(sendPlan({ text: 'a\r', bracketed: false, submit: false })).toHaveLength(1);
});

test('popover key map', () => {
	expect(popoverKey({ key: 'Enter', shiftKey: false, altKey: false })).toBe('send');
	expect(popoverKey({ key: 'Enter', shiftKey: true, altKey: false })).toBe(null);
	expect(popoverKey({ key: 'Enter', shiftKey: false, altKey: true })).toBe('insert');
	expect(popoverKey({ key: 'Escape', shiftKey: false, altKey: false })).toBe('cancel');
	expect(popoverKey({ key: 'Tab', shiftKey: false, altKey: false, ctrlKey: true })).toBe('nextTarget');
	expect(popoverKey({ key: 'Tab', shiftKey: false, altKey: false })).toBe(null);
	expect(popoverKey({ key: 'a', shiftKey: false, altKey: false })).toBe(null);
	expect(popoverKey({ key: 'Enter', shiftKey: false, altKey: false, isComposing: true })).toBe(null);
});

test('alt+k only from viewer or tree', () => {
	const k = { code: 'KeyK', altKey: true, ctrlKey: false, metaKey: false, shiftKey: false };
	expect(isMentionKey(k, 'viewer')).toBe(true);
	expect(isMentionKey(k, 'tree')).toBe(true);
	expect(isMentionKey(k, 'terminal')).toBe(false);
	expect(isMentionKey({ ...k, ctrlKey: true }, 'viewer')).toBe(false);
	expect(isMentionKey({ ...k, altKey: false }, 'viewer')).toBe(false);
});

test('mention ref quotes only what a shell needs', () => {
	const t = (...a: Parameters<typeof mentionRef>) => mentionRef(...a)?.text ?? null;
	expect(t('src/a.ts', [4, 6], 'path', false)).toBe('src/a.ts:4-6');
	expect(t('my dir/a.ts', null, 'path', false)).toBe("'my dir/a.ts'");
	expect(t('src/a.ts', [1, 1], 'at', false)).toBe('@src/a.ts#L1');
	expect(t('a%b.ts', null, 'path', true)).toBeNull();
	expect(t('a\u2019b', null, 'path', true)).toBeNull();
	expect(t('a\nb', null, 'path', false)).toBeNull();
});

test('at format falls back to a quoted path for special characters', () => {
	for (const rel of ['$(touch x).ts', 'a`b`.ts', 'a;b.ts', 'my dir/a.ts', "it's.ts", 'a&b.ts']) {
		const r = mentionRef(rel, [1, 2], 'at', false)!;
		expect(r.fallback).toBe(true);
		expect(r.text.startsWith('@')).toBe(false);
		expect(r.text.startsWith("'")).toBe(true);
	}
	expect(mentionRef('src/\u00e9t\u00e9.ts', null, 'at', false)).toEqual({ text: '@src/\u00e9t\u00e9.ts', fallback: false });
	expect(mentionRef('a b.ts', null, 'path', false)!.fallback).toBe(false);
	expect(mentionRef('a&b.ts', null, 'at', true)).toBeNull();
});

test('hasControl rejects bidi, format and line separator characters', () => {
	for (const c of ['\u200b', '\u200f', '\u2028', '\u2029', '\u202a', '\u202e', '\u2066', '\u2069']) {
		expect(hasControl(`a${c}b.ts`)).toBe(true);
		expect(mentionRef(`a${c}b.ts`, null, 'path', false)).toBeNull();
	}
});

test('windows at format drops comma from the safe set', () => {
	expect(mentionRef('a,b.ts', null, 'at', false)).toEqual({ text: '@a,b.ts', fallback: false });
	expect(mentionRef('a,b.ts', null, 'at', true)).toEqual({ text: "'a,b.ts'", fallback: true });
});

test('plain shell pane: no file content, no Enter, detail kept on one line', () => {
	expect(mentionPolicy({ agent: null })).toEqual({ agent: false, include: false, submit: false });
	expect(mentionPolicy(undefined)).toEqual({ agent: false, include: false, submit: false });
	expect(mentionPolicy({ agent: 'codex' })).toEqual({ agent: true, include: true, submit: true });
	const o = buildMention({ ref: 'a.ts:1-2', detail: 'cek\nrm -rf ~', include: { lang: 'ts', text: 'x\ny' }, mode: 'send', policy: SHELL });
	expect(o).toEqual({ text: 'a.ts:1-2 cek rm -rf ~', bracketed: false, submit: false });
	expect(sendPlan(o).map((s) => s.method)).toEqual(['pane.send_text']);
	expect(buildMention({ ref: 'a', detail: 'x', include: null, mode: 'send', policy: SHELL }).submit).toBe(false);
});

test('table mention ref', () => {
	expect(tableMentionRef('data/laporan.xlsx', 'Sheet1!A2:C10', 'path', false)?.text).toBe('data/laporan.xlsx Sheet1!A2:C10');
	expect(tableMentionRef('data.csv', 'baris 3–10', 'at', false)?.text).toBe('@data.csv baris 3–10');
	expect(tableMentionRef('my file.csv', 'baris 2', 'path', false)?.text).toBe("'my file.csv' baris 2");
	expect(tableMentionRef('a.csv', 'baris 2\x1b[31m', 'path', false)?.text).toBe('a.csv baris 2[31m');
	expect(tableMentionRef('a\nb.csv', 'baris 2', 'path', false)).toBeNull();
});

test('table include goes out as a tsv fence', () => {
	const out = buildMention({ ref: 'a.csv baris 2–3', detail: 'cek', include: { lang: 'tsv', text: 'x\ty\n1\t2' }, mode: 'send', policy: { agent: true, include: true, submit: true } });
	expect(out.text).toBe('a.csv baris 2–3\n```tsv\nx\ty\n1\t2\n```\ncek');
	expect(out.bracketed).toBe(true);
});
