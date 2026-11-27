import * as api from './api';
import { restartApp } from './stores';

export type MigrationStatus = 'ready' | 'legacyRunning';

/** Re-runs the data migration; restarts the app once it can proceed. */
export async function retryMigration(): Promise<MigrationStatus> {
	const status = await api.migrationRetry();
	if (status === 'ready') await restartApp();
	return status;
}
