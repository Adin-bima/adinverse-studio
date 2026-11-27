import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';

const retry = vi.fn();
const restart = vi.fn();
vi.mock('../lib/api', () => ({ migrationRetry: () => retry(), errorText: (e: unknown) => String(e) }));
vi.mock('../lib/stores', () => ({ restartApp: () => restart() }));

import MigrationScreen from './MigrationScreen.svelte';
import { retryMigration } from '../lib/migration';

beforeEach(() => {
	retry.mockReset();
	restart.mockReset();
});

describe('MigrationScreen', () => {
	it('shows the legacy-running message and retry button', () => {
		const { body } = render(MigrationScreen, { props: { onRetry: () => {} } });
		expect(body).toContain('Herdr Shell lama masih berjalan. Tutup dulu, lalu klik Coba lagi.');
		expect(body).toContain('Coba lagi');
	});

	it('restarts the app when retry reports ready', async () => {
		retry.mockResolvedValue('ready');
		expect(await retryMigration()).toBe('ready');
		expect(restart).toHaveBeenCalledOnce();
	});

	it('stays put while the legacy app still runs', async () => {
		retry.mockResolvedValue('legacyRunning');
		expect(await retryMigration()).toBe('legacyRunning');
		expect(restart).not.toHaveBeenCalled();
	});
});
