import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { SessionView } from './types';

export type SessionInfo = {
	name: string;
	status: 'running' | 'stopped';
	dir: string;
	socket: string;
};

export type Persisted = {
	openTabs: string[];
	active: string | null;
	collapsed: Record<string, string[]>;
	sidebarWidth: number;
	sidebarOpen: boolean;
};

export type LiveStatus = 'connecting' | 'running' | 'stopped' | 'error';

export type StatusEvent = { name: string; status: LiveStatus; message?: string };
export type PtySize = { cols: number; rows: number };
/** `ptySize` is the PTY size the view's layout describes (null before the first). */
export type ViewEvent = { name: string; view: SessionView; ptySize: PtySize | null };
export type FocusTargetEvent = { name: string; workspaceId: string; paneId: string };

export const listSessions = () => invoke<SessionInfo[]>('list_sessions');
export const loadPersisted = () => invoke<Persisted>('load_persisted');
export const savePersisted = (p: Persisted) => invoke<null>('save_persisted', { p });

/** PTY bytes arrive on a fresh channel as raw ArrayBuffers. */
export function attach(
	name: string,
	cols: number,
	rows: number,
	onBytes: (bytes: Uint8Array) => void
): Promise<null> {
	const onData = new Channel<ArrayBuffer>();
	onData.onmessage = (buf) => onBytes(new Uint8Array(buf));
	return invoke<null>('attach', { name, cols, rows, onData });
}

export const detach = (name: string) => invoke<null>('detach', { name });
export const createSession = (name: string, cwd: string) =>
	invoke<null>('create_session', { name, cwd });
export const stopSession = (name: string) => invoke<null>('stop_session', { name });
export const ptyWrite = (name: string, data: string) => invoke<null>('pty_write', { name, data });
export const ptyResize = (name: string, cols: number, rows: number) =>
	invoke<null>('pty_resize', { name, cols, rows });
export const herdrCall = <T = unknown>(name: string, method: string, params: unknown) =>
	invoke<T>('herdr_call', { name, method, params });
export const setActiveSession = (name: string | null) =>
	invoke<null>('set_active_session', { name });

export const onSessionView = (cb: (e: ViewEvent) => void): Promise<UnlistenFn> =>
	listen<ViewEvent>('session-view', (e) => cb(e.payload));
export const onSessionStatus = (cb: (e: StatusEvent) => void): Promise<UnlistenFn> =>
	listen<StatusEvent>('session-status', (e) => cb(e.payload));
export const onFocusTarget = (cb: (e: FocusTargetEvent) => void): Promise<UnlistenFn> =>
	listen<FocusTargetEvent>('focus-target', (e) => cb(e.payload));

/** Backend errors are plain strings; anything else is stringified. */
export function errorText(e: unknown): string {
	return typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
}
