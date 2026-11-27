import type { MenuModel } from './menus';

export type SessionCount = { session: string; count?: number };

/** Sessions other than `active` with how many of `items` each has, by name. */
export function countBySession(items: { session: string }[], active: string | null): SessionCount[] {
	const m = new Map<string, number>();
	for (const it of items) if (it.session !== active) m.set(it.session, (m.get(it.session) ?? 0) + 1);
	return [...m].map(([session, count]) => ({ session, count })).sort((a, b) => a.session.localeCompare(b.session));
}

/** Menu to pick one of several sessions; the item id is the session name. */
export function sessionPickMenu(sessions: SessionCount[]): MenuModel {
	return {
		items: sessions.map((s) => ({
			id: s.session,
			label: s.count === undefined ? s.session : `${s.session} · ${s.count}`
		}))
	};
}

/** Only the sessions herdr currently lists; a stale or truncated name is not a target. */
export function existingSessions(sessions: SessionCount[], known: string[]): SessionCount[] {
	const set = new Set(known);
	return sessions.filter((s) => set.has(s.session));
}
