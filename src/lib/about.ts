export const HERDR_URL = 'https://herdr.dev';

/** Text lines of the "Tentang" settings section. */
export function aboutLines(appVersion: string, herdrVersion: string | null): string[] {
	return [`Adinverse Studio ${appVersion}`, herdrVersion ? `Engine: herdr ${herdrVersion}` : 'Engine: herdr'];
}

/** herdr version reported by the active session view. */
export function engineVersion(
	views: Record<string, { version: string | null }>,
	active: string | null
): string | null {
	return (active ? views[active]?.version : null) ?? null;
}
