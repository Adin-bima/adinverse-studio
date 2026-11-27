export type RefFormat = 'path' | 'at';

/** herdr's key name for Enter in `pane.send_keys` (verified live; lowercase like `esc`). */
export const ENTER_KEY = 'enter';

const BRACKET_START = '\x1b[200~';
const BRACKET_END = '\x1b[201~';

const PASTE_MARKS = /\x1b\[20[01]~/g;
// ESC, other C0 controls (not \n, \t), DEL and C1 controls.
const CONTROLS = /[\x00-\x08\x0b-\x1f\x7f-\x9f]/g;

/**
 * Text that is safe to type into a pane: paste markers and ESC sequences removed,
 * \r\n and \r turned into \n, other control bytes dropped.
 */
export function sanitize(s: string): string {
	let prev: string;
	do {
		prev = s;
		s = s.replace(PASTE_MARKS, '');
	} while (s !== prev);
	return s.replace(/\r\n?/g, '\n').replace(CONTROLS, '');
}

/** True when `s` has a newline, carriage return or any other control byte. */
export function hasControl(s: string): boolean {
	return /[\x00-\x1f\x7f-\x9f\u200b-\u200f\u2028\u2029\u202a-\u202e\u2066-\u2069]/.test(s);
}

const SHELL_SAFE = /^[A-Za-z0-9_@%+=:,./-]+$/;
// PowerShell treats `@`, `,` and `%` specially and cmd expands `%VAR%`; backslash is the separator.
const WIN_SAFE = /^[A-Za-z0-9_+=:./\\-]+$/;
// PowerShell accepts these typographic quotes as single quotes.
// cmd.exe also acts on & | < > ^ % ! even where PowerShell would not.
const WIN_UNQUOTABLE = /[\u2018\u2019\u201a\u201b&|<>^%!\x00-\x1f\x7f-\x9f]/;

/**
 * Quotes a path for a shell: POSIX single quotes, or PowerShell single quotes on Windows
 * (nothing is expanded inside them). Returns null when the name cannot be quoted safely.
 */
export function shellQuote(path: string, windows: boolean): string | null {
	if (windows) {
		if (WIN_UNQUOTABLE.test(path)) return null;
		return WIN_SAFE.test(path) ? path : `'${path.replace(/'/g, "''")}'`;
	}
	if (SHELL_SAFE.test(path)) return path;
	return `'${path.replace(/'/g, `'\\''`)}'`;
}

/** Largest `include.text` that is sent along (UTF-8 bytes). */
export const INCLUDE_MAX_BYTES = 65536;

export function includeTooLarge(text: string): boolean {
	return new TextEncoder().encode(text).length > INCLUDE_MAX_BYTES;
}

/** `src/a.ts:42-46`, or `@src/a.ts#L42-46` for the `at` format; no range gives the path alone. */
export function formatRef(rel: string, range: [number, number] | null, fmt: RefFormat): string {
	const [from, to] = range ?? [0, 0];
	const span = !range ? '' : from === to ? `${from}` : `${from}-${to}`;
	if (fmt === 'at') return `@${rel}${range ? `#L${span}` : ''}`;
	return range ? `${rel}:${span}` : rel;
}

/** Fenced code block; the fence grows past any backtick run inside `lines`. */
export function fence(lang: string, lines: string): string {
	let longest = 0;
	for (const m of lines.matchAll(/`+/g)) longest = Math.max(longest, m[0].length);
	const bar = '`'.repeat(Math.max(3, longest + 1));
	return `${bar}${lang}\n${lines}\n${bar}`;
}

export type Outgoing = { text: string; bracketed: boolean; submit: boolean };

export const PLAIN_SHELL_NOTICE = 'Isi baris hanya untuk pane agent';

export type MentionPolicy = { agent: boolean; include: boolean; submit: boolean };

/**
 * What may go to a pane. A plain shell (no agent, or a pane we no longer know) never
 * gets file content and never gets Enter: only the reference is typed in.
 */
export function mentionPolicy(pane: { agent: string | null } | null | undefined): MentionPolicy {
	const agent = !!pane?.agent;
	return { agent, include: agent, submit: agent };
}

/** Everything is sanitized here, so no caller can smuggle control bytes into a pane. */
export function buildMention(o: {
	ref: string;
	detail: string;
	include: { lang: string; text: string } | null;
	mode: 'send' | 'insert';
	policy: MentionPolicy;
}): Outgoing {
	const ref = sanitize(o.ref);
	let detail = sanitize(o.detail).trim();
	// A plain shell may run a pasted newline as Enter, so the detail stays on one line.
	if (!o.policy.agent) detail = detail.replace(/\s*\n\s*/g, ' ');
	// Over the cap the lines are left out and only the reference goes.
	const include = o.policy.include && o.include && !includeTooLarge(o.include.text) ? o.include : null;
	let text = include
		? `${ref}\n${fence(sanitize(include.lang).replace(/[^\w+#.-]/g, ''), sanitize(include.text))}${detail ? `\n${detail}` : ''}`
		: `${ref}${detail ? ` ${detail}` : ''}`;
	if (!text.includes('\n')) text = text.replace(/\t/g, ' ');
	return { text, bracketed: text.includes('\n'), submit: o.policy.submit && o.mode === 'send' && detail !== '' };
}

export type SendStep = { method: string; params: (paneId: string) => object };

/**
 * Multi-line text goes in as one bracketed paste; Enter only follows when `submit`.
 * The text is sanitized again, so a hand-built `Outgoing` is just as safe.
 */
export function sendPlan(out: Outgoing): SendStep[] {
	const clean = sanitize(out.text);
	const multi = out.bracketed || clean.includes('\n');
	// A bare tab would trigger shell completion.
	const text = multi ? BRACKET_START + clean + BRACKET_END : clean.replace(/\t/g, ' ');
	const steps: SendStep[] = [{ method: 'pane.send_text', params: (pane_id) => ({ pane_id, text }) }];
	if (out.submit) steps.push({ method: 'pane.send_keys', params: (pane_id) => ({ pane_id, keys: [ENTER_KEY] }) });
	return steps;
}

type KeyLike = { key: string; shiftKey: boolean; altKey: boolean; ctrlKey?: boolean; isComposing?: boolean };

/** What a key does inside the popover; Shift+Enter is a plain newline. */
export function popoverKey(e: KeyLike): 'send' | 'insert' | 'cancel' | 'nextTarget' | null {
	if (e.isComposing) return null;
	if (e.key === 'Escape') return 'cancel';
	if (e.key === 'Tab' && e.ctrlKey && !e.altKey) return 'nextTarget';
	if (e.key === 'Enter' && !e.shiftKey) return e.altKey ? 'insert' : 'send';
	return null;
}

/** Alt+K opens the popover from the viewer or the tree, never from a terminal. */
export function isMentionKey(
	e: { code: string; altKey: boolean; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean },
	from: 'viewer' | 'tree' | 'terminal'
): boolean {
	return from !== 'terminal' && e.code === 'KeyK' && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey;
}

const AT_SAFE = /^[\p{L}\p{N}._\/+@,=:~-]+$/u;
// PowerShell splits arguments on `,`.
const AT_SAFE_WIN = /^[\p{L}\p{N}._\/+@=:~-]+$/u;

/**
 * The reference text for a file, a line range or a folder; null when the name cannot be quoted.
 * The `at` form is not quoted, so a name with shell-special characters goes out as the
 * quoted path form instead (`fallback`).
 */
export function mentionRef(
	rel: string,
	range: [number, number] | null,
	fmt: RefFormat,
	windows: boolean
): { text: string; fallback: boolean } | null {
	if (hasControl(rel)) return null;
	if (fmt === 'at' && (windows ? AT_SAFE_WIN : AT_SAFE).test(rel)) return { text: formatRef(rel, range, 'at'), fallback: false };
	const text = shellQuote(formatRef(rel, range, 'path'), windows);
	return text === null ? null : { text, fallback: fmt === 'at' };
}

export const FALLBACK_NOTICE = 'Nama file berisi karakter khusus, dikirim sebagai path berkutip';

/** The reference for a table range: the file reference, a space, then the sanitized range text. */
export function tableMentionRef(
	rel: string,
	suffix: string,
	fmt: RefFormat,
	windows: boolean
): { text: string; fallback: boolean } | null {
	const r = mentionRef(rel, null, fmt, windows);
	return r === null ? null : { text: `${r.text} ${sanitize(suffix)}`, fallback: r.fallback };
}
