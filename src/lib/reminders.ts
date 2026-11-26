import { writable } from 'svelte/store';
import { actionItem, type PaletteItem } from './palette';
import * as api from './api';
import { focusSpace } from './navigate';
import { activate, active } from './stores';
import { get } from 'svelte/store';

export type ReminderOrigin = {
	session?: string | null;
	workspaceId?: string | null;
	tabId?: string | null;
	paneId?: string | null;
};

export type Reminder = {
	id: string;
	at: string;
	message: string;
	title: string | null;
	origin: ReminderOrigin;
	created: string;
	state: 'active' | 'done';
	fired: boolean;
};

export type ReminderRow = { id: string; when: string; text: string; overdue: boolean };

const DAYS = ['Min', 'Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];

const pad = (n: number) => String(n).padStart(2, '0');
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** Same wording as the CLI: `Hari ini 09:00`, `Besok 09:00`, else `Jum 27 Nov 09:00`. */
export function whenLabel(at: Date, now: Date): string {
	const time = `${pad(at.getHours())}:${pad(at.getMinutes())}`;
	const dayDiff = Math.round((startOfDay(at) - startOfDay(now)) / 86_400_000);
	if (dayDiff === 0) return `Hari ini ${time}`;
	if (dayDiff === 1) return `Besok ${time}`;
	return `${DAYS[at.getDay()]} ${at.getDate()} ${MONTHS[at.getMonth()]} ${time}`;
}

/** Active reminders, earliest first. Text is never shortened. */
export function reminderRows(list: Reminder[], now: Date): ReminderRow[] {
	return list
		.filter((r) => r.state === 'active')
		.map((r) => ({ r, at: new Date(r.at) }))
		.sort((a, b) => a.at.getTime() - b.at.getTime())
		.map(({ r, at }) => ({
			id: r.id,
			when: whenLabel(at, now),
			text: r.message,
			overdue: r.fired || at.getTime() <= now.getTime()
		}));
}

/** Reminder entries for the command palette (`PaletteCtx.extra`). */
export function reminderPaletteCommands(actions: { create: () => void }): PaletteItem[] {
	return [actionItem('reminder.create', 'Buat pengingat…', actions.create)];
}

export const reminders = writable<Reminder[]>([]);

export async function loadReminders() {
	reminders.set(await api.remindersList());
}

/** Opens the session tab, then the space and pane the reminder was created from. */
export async function focusOrigin(r: Reminder) {
	const { session, workspaceId, paneId } = r.origin;
	if (!session) return;
	if (get(active) !== session) activate(session);
	if (workspaceId) await focusSpace(session, workspaceId);
	if (paneId) {
		try {
			await api.herdrCall(session, 'pane.focus', { pane_id: paneId });
		} catch {
			// The pane may be gone; the space focus above is enough.
		}
	}
}

/** Which reminder form the sidebar shows: a new reminder, a time change, or none. */
export type ReminderFormState = { mode: 'create' } | { mode: 'edit'; id: string } | null;
export const reminderForm = writable<ReminderFormState>(null);
export const openReminderForm = () => reminderForm.set({ mode: 'create' });
