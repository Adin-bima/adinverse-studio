import { get, writable } from 'svelte/store';
import type { MenuModel } from './menus';
import { viewportRect } from './uiscale';

export type OpenMenu = {
	/** Same id = same menu; a new id resets the menu's state and focus. */
	id: number;
	model: MenuModel;
	at: { x: number; y: number };
	onPick: (id: string) => void;
	/** Element that had focus before the menu opened; it gets focus back. */
	returnFocus: HTMLElement | null;
};

/** The one open context menu, or null. */
export const menu = writable<OpenMenu | null>(null);
let nextId = 1;

/** Opens `model` at a viewport point, replacing any open menu. */
export function openMenu(
	model: MenuModel,
	at: { x: number; y: number },
	onPick: (id: string) => void
): void {
	const prev = get(menu);
	const focused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
	menu.set({ id: nextId++, model, at, onPick, returnFocus: prev?.returnFocus ?? focused });
}

/**
 * Swaps the model of the open menu when it is still the one showing `prev` (for a header
 * filled in late). The items should be the same; open submenus and focus are kept.
 */
export function updateOpenMenu(prev: MenuModel, next: MenuModel): void {
	const m = get(menu);
	if (m && m.model === prev) menu.set({ ...m, model: next });
}

export function closeMenu(): void {
	menu.set(null);
}

/** Where a menu opened from the keyboard appears: below the start of `el`. */
export function anchorBelow(el: Element): { x: number; y: number } {
	const r = viewportRect(el);
	return { x: r.left, y: r.bottom };
}

/** Menu point for a `contextmenu` event; keyboard-opened ones (no pointer) use the target. */
export function menuPoint(e: MouseEvent): { x: number; y: number } {
	if (e.clientX !== 0 || e.clientY !== 0) return { x: e.clientX, y: e.clientY };
	const el = e.currentTarget instanceof Element ? e.currentTarget : null;
	return el ? anchorBelow(el) : { x: e.clientX, y: e.clientY };
}

export type ConfirmRequest = {
	title: string;
	body: string;
	detail?: string;
	warning?: string;
	/** Status line while something is still being checked, such as "Memeriksa perubahan…". */
	status?: string;
	confirmLabel: string;
	danger?: boolean;
	checkbox?: { label: string; checked: boolean };
	resolve: (r: { checked: boolean } | null) => void;
};

/** The confirm button stays off while a check (`status`) is still running. */
export const confirmBlocked = (req: Pick<ConfirmRequest, 'status'>): boolean => !!req.status;

/** The confirmation dialog on screen, or null. */
export const confirmRequest = writable<ConfirmRequest | null>(null);

/** Shows the confirmation dialog; resolves to the checkbox state, or null when cancelled. */
export function askConfirm(
	req: Omit<ConfirmRequest, 'resolve'>
): Promise<{ checked: boolean } | null> {
	return askConfirmLive(req).answer;
}

type ConfirmPatch = Partial<Pick<ConfirmRequest, 'body' | 'detail' | 'warning' | 'status'>>;

/**
 * Like `askConfirm`, but the dialog opens at once and `update` fills in text
 * that arrives later. An update after this dialog was answered or replaced
 * does nothing.
 */
export function askConfirmLive(req: Omit<ConfirmRequest, 'resolve'>): {
	answer: Promise<{ checked: boolean } | null>;
	update: (patch: ConfirmPatch) => void;
} {
	get(confirmRequest)?.resolve(null);
	let mine: ConfirmRequest['resolve'] | null = null;
	const answer = new Promise<{ checked: boolean } | null>((resolve) => {
		mine = resolve;
		confirmRequest.set({ ...req, resolve });
	});
	const update = (patch: ConfirmPatch) =>
		confirmRequest.update((cur) => (cur && cur.resolve === mine ? { ...cur, ...patch } : cur));
	return { answer, update };
}
