import { derived, get, writable } from 'svelte/store';
import {
	Alert02Icon,
	AlertCircleIcon,
	AlarmClockIcon,
	CheckmarkCircle02Icon,
	Message01Icon,
	TaskDone01Icon,
	TaskRemove01Icon
} from '@hugeicons/core-free-icons';
import type { IconSvgObject } from '@hugeicons/svelte';
import * as api from './api';
import { jumpToAgent, navError } from './navigate';
import { views } from './stores';
import { toast } from './toast';
import type { InboxEntry, InboxKind, SessionView } from './types';

export const INBOX_CAP = 200;

export const inbox = writable<InboxEntry[]>([]);
export const inboxUnread = derived(inbox, unreadCount);
/** Whether the notification panel is open; the palette and the bell both set it. */
export const inboxOpen = writable(false);

export function unreadCount(list: InboxEntry[]): number {
	return list.filter((e) => !e.read).length;
}

/** Appends unless the id exists; the oldest entries beyond `cap` are dropped. */
export function applyAdded(list: InboxEntry[], e: InboxEntry, cap = INBOX_CAP): InboxEntry[] {
	if (list.some((x) => x.id === e.id)) return list;
	const next = [...list, e];
	return next.length > cap ? next.slice(next.length - cap) : next;
}

/** `99+` above 99, so the badge never grows wide. */
export function badgeText(n: number): string {
	return n > 99 ? '99+' : String(n);
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

export function relTime(at: string, now: Date): string {
	const t = new Date(at);
	const secs = (now.getTime() - t.getTime()) / 1000;
	if (!(secs >= 60)) return 'baru saja';
	if (secs < 3600) return `${Math.floor(secs / 60)} mnt lalu`;
	const dayDiff = Math.round((startOfDay(now) - startOfDay(t)) / 86_400_000);
	if (dayDiff === 0) return `${Math.floor(secs / 3600)} jam lalu`;
	if (dayDiff === 1) return 'kemarin';
	return `${t.getDate()} ${MONTHS[t.getMonth()]}`;
}

const ICONS: Record<InboxKind, IconSvgObject> = {
	agentDone: CheckmarkCircle02Icon,
	agentBlocked: AlertCircleIcon,
	reminder: AlarmClockIcon,
	reminderMissed: AlarmClockIcon,
	alert: Alert02Icon,
	limit: Alert02Icon,
	queueDone: TaskDone01Icon,
	queueFailed: TaskRemove01Icon,
	message: Message01Icon
};

/** Semantic color token per kind; the icon and the row's left bar use it. */
const COLORS: Record<InboxKind, string> = {
	agentDone: 'var(--ok)',
	agentBlocked: 'var(--warn)',
	reminder: 'var(--space-c4)',
	reminderMissed: 'var(--space-c6)',
	alert: 'var(--crit)',
	limit: 'var(--low)',
	queueDone: 'var(--working)',
	queueFailed: 'var(--danger)',
	message: 'var(--dim)'
};

export function colorFor(kind: InboxKind): string {
	return COLORS[kind] ?? 'var(--dim)';
}

const KIND_NAMES: Record<InboxKind, string> = {
	agentDone: 'Agent selesai',
	agentBlocked: 'Agent butuh kamu',
	reminder: 'Pengingat',
	reminderMissed: 'Pengingat terlewat',
	alert: 'Peringatan',
	limit: 'Batas tercapai',
	queueDone: 'Antrean selesai',
	queueFailed: 'Antrean gagal',
	message: 'Pesan'
};

export function kindName(kind: InboxKind): string {
	return KIND_NAMES[kind] ?? 'Pesan';
}

/** Newest first, split into unread ("Baru") and read ("Sebelumnya"). */
export function groupEntries(list: InboxEntry[]): { fresh: InboxEntry[]; older: InboxEntry[] } {
	const newest = [...list].reverse();
	return { fresh: newest.filter((e) => !e.read), older: newest.filter((e) => e.read) };
}

export type AllState = 'none' | 'some' | 'all';

export function allState(order: string[], selected: string[]): AllState {
	if (selected.length === 0 || order.length === 0) return 'none';
	return order.every((id) => selected.includes(id)) ? 'all' : 'some';
}

export function iconFor(kind: InboxKind): IconSvgObject {
	return ICONS[kind] ?? Message01Icon;
}

/**
 * Entry targets come from a persisted file, so they are untrusted: the session
 * must be attached and both ids must exist in its current view.
 */
export function validTarget(
	target: NonNullable<InboxEntry['target']>,
	allViews: Record<string, SessionView | undefined>
): boolean {
	if (!Object.hasOwn(allViews, target.name)) return false;
	const v = allViews[target.name];
	if (!v) return false;
	if (!v.workspaces.some((w) => w.id === target.workspaceId)) return false;
	return v.panes.some((p) => p.id === target.paneId && p.workspaceId === target.workspaceId);
}

/** Focuses the entry's target when it still exists; otherwise only a toast. */
export async function openEntry(e: InboxEntry): Promise<boolean> {
	if (!e.target) return false;
	if (!validTarget(e.target, get(views))) {
		toast('Target sudah tidak ada');
		return false;
	}
	await jumpToAgent({ session: e.target.name, workspaceId: e.target.workspaceId, paneId: e.target.paneId });
	// A failed jump leaves its message in `navError`; the panel then stays open.
	return get(navError) === '';
}

let seq = 0;
/** Re-reads the list; a slower, older answer never overwrites a newer one. */
export async function reloadInbox(): Promise<void> {
	const mine = ++seq;
	const f = await api.inboxList();
	if (mine === seq) inbox.set(f.entries);
}

/** Loads once, then re-syncs on every `inbox-changed` (event counts are not trusted). */
export async function initInbox(): Promise<() => void> {
	const unlisten = await api.onInboxChanged(() => {
		reloadInbox().catch(() => {});
	});
	await reloadInbox().catch(() => {});
	return unlisten;
}
