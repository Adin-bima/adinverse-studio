import { writable } from 'svelte/store';

export type ToastAction = { label: string; run: () => void };
export type ToastItem = { id: number; text: string; action?: ToastAction };

const TOAST_MS = 4000;
const ACTION_TOAST_MS = 10000;
let nextId = 1;

/** Toasts on screen, oldest first. */
export const toasts = writable<ToastItem[]>([]);

export function dismissToast(id: number): void {
	toasts.update((list) => list.filter((t) => t.id !== id));
}

/** Short message in the corner; it goes away after 4 s (10 s when it has an action). */
export function toast(text: string, action?: ToastAction): void {
	const id = nextId++;
	toasts.update((list) => [...list, { id, text, action }]);
	setTimeout(() => dismissToast(id), action ? ACTION_TOAST_MS : TOAST_MS);
}
