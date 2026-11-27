import { get, writable } from 'svelte/store';
import * as api from './api';
import { lastActivePane, paneLabel, type PaneRef } from './last-pane';
import { buildMention, FALLBACK_NOTICE, mentionPolicy, mentionRef, sendPlan, type Outgoing } from './mention';
import { openPane } from './navigate';
import { active, mentionFormat, views } from './stores';
import { toast } from './toast';

/** Last active pane if it still exists, else the focused pane of the active session. */
export function targetPane(notify = true): PaneRef | null {
	const v = get(views);
	const last = get(lastActivePane);
	if (last && paneLabel(last, v)) return last;
	if (last && notify) toast('Pane terakhir sudah tertutup, dikirim ke pane fokus');
	const session = get(active);
	const paneId = session ? v[session]?.focusedPaneId : null;
	return session && paneId ? { session, paneId } : null;
}

/** What the popover is about: a file, a line range of it, or a folder. */
export type MentionDraft = {
	root: string;
	rel: string;
	range: [number, number] | null;
	isDir: boolean;
	/** Viewport point the popover opens near. */
	at: { x: number; y: number };
	/** Set for a table range; `range` stays null then. */
	table?: {
		suffix: string;
		preview: string[][];
		rowNames: string[];
		colNames: string[];
		include: () => Promise<string>;
	};
};

/** The open popover, or null; the popover component exists only while this is set. */
export const mentionDraft = writable<MentionDraft | null>(null);

/**
 * Loads the popover component for an open draft. If its chunk cannot load, the draft is
 * dropped: nothing would show it, and a later mention must be able to start afresh.
 */
export function loadMentionUi<T>(load: () => Promise<T>): Promise<T> {
	return load().catch((e) => {
		mentionDraft.set(null);
		throw e;
	});
}

export const isWindows = () => navigator.platform.startsWith('Win');

/** Sends `out` to `ref` through herdr; returns the error text, or null on success. */
export async function trySend(ref: PaneRef, out: Outgoing): Promise<string | null> {
	try {
		for (const step of sendPlan(out)) await api.herdrCall(ref.session, step.method, step.params(ref.paneId));
		return null;
	} catch (e) {
		return api.errorText(e);
	}
}

/** Sends `out` to `ref`; text is inserted, Enter only when `out.submit`. Toasts the result. */
export async function sendToPane(ref: PaneRef, out: Outgoing): Promise<boolean> {
	const err = await trySend(ref, out);
	if (err) {
		toast(err);
		return false;
	}
	toastSent(ref);
	return true;
}

export function toastSent(ref: PaneRef) {
	const label = paneLabel(ref, get(views));
	toast(`Terkirim ke ${label?.name ?? 'pane'}`, { label: 'Buka pane', run: () => void openPane(ref) });
}

/** Inserts the file's path (no Enter) into the last active pane. */
export async function sendPathToFocusedPane(_root: string, rel: string): Promise<void> {
	const ref = targetPane();
	if (!ref) return void toast('Belum ada pane tujuan');
	const r = mentionRef(rel, null, get(mentionFormat), isWindows());
	if (r === null) return void toast('Nama file tidak bisa dikutip dengan aman');
	if (r.fallback) toast(FALLBACK_NOTICE);
	await sendToPane(ref, buildMention({ ref: r.text, detail: '', include: null, mode: 'insert', policy: mentionPolicy(null) }));
}
