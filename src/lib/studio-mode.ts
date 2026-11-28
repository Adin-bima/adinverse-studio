export type SidebarMode = 'default' | 'studio';

/** Stored mode of a session; anything but "studio" (or no session) is the default. */
export function storedMode(map: Record<string, string> | undefined, session: string | null): SidebarMode {
	return session !== null && map?.[session] === 'studio' ? 'studio' : 'default';
}

/** Studio only takes effect while the team feature is on. */
export function effectiveMode(stored: SidebarMode, featureOn: boolean): SidebarMode {
	return stored === 'studio' && featureOn ? 'studio' : 'default';
}

/** New map with the session's mode; default removes the key. The input is not changed. */
export function withMode(
	map: Record<string, 'studio'>,
	session: string,
	mode: SidebarMode
): Record<string, 'studio'> {
	const next = { ...map };
	if (mode === 'studio') next[session] = 'studio';
	else delete next[session];
	return next;
}
