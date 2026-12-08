import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';
import { isSafeExternal } from './links';
import { toast } from './toast';
import type {
	CellDetail,
	DirChangedEvent,
	FileChangedEvent,
	FileContent,
	FsEntry,
	GitMark,
	InboxEntry,
	SearchHits,
	SessionView,
	TableMeta,
	TablePage,
	TableViewReq
} from './types';
import type { Reminder } from './reminders';
import type { LimitEvent, Limits } from './limits';
import type { MemorySample, MemoryStatus } from './memory';
import type { QueueFile, QueuedTask, TaskSpec } from './queue';
import type { Change, ChangeResult, McpAgents } from './mcp-install';

export type SessionInfo = {
	name: string;
	status: 'running' | 'stopped';
	dir: string;
	socket: string;
};

/** `path`: the space's folder when it was saved; missing in entries from older versions. */
/** `done`: the agent marked the work done; until then the space cannot be closed or removed. */
export type FavSpace = { session: string; workspaceId: string; label: string; path?: string; done?: boolean };
export type FavSession = { name: string; autoOpen: boolean };
/** A layout tree without pane ids. */
export type SavedLayout = { name: string; root: unknown };

export type Persisted = {
	openTabs: string[];
	active: string | null;
	collapsed: Record<string, string[]>;
	sidebarWidth: number;
	sidebarOpen: boolean;
	/** Key `repo:<repoKey>` or `ws:<session>:<workspaceId>`, value 0..7. */
	colors: Record<string, number>;
	/** Folder of each `ws:` color key, to drop a color when herdr reuses the space id. */
	colorPaths: Record<string, string>;
	favoriteSpaces: FavSpace[];
	favoriteSessions: FavSession[];
	/** Session, then pane id, to the `stateChangeSeq` already seen. */
	seen: Record<string, Record<string, number>>;
	layouts: SavedLayout[];
	mirrored: boolean;
	explorerOpen: boolean;
	treeWidth: number;
	viewerWidth: number;
	showIgnored: boolean;
	viewerSplit: 'row' | 'column';
	viewerRatio: number;
	mentionIncludeLines: boolean;
	mentionFormat: 'path' | 'at';
	/** Per session, sidebar group key to its sort mode; absent = herdr order. */
	groupSort: Record<string, Record<string, string>>;
	/** Per session, only the Studio sidebar mode is stored; absent = default. */
	sidebarMode: Record<string, 'studio'>;
	terminalMinimized: boolean;
	viewerHidden: boolean;
	/** Whole-window zoom factor, 0.5-2. */
	uiZoom: number;
	/** Viewer-area zoom factor, 0.5-2. */
	viewerZoom: number;
	renderMode: string;
	/** Terminal renderer: auto (DOM on Linux, WebGL elsewhere), webgl or dom. */
	terminalRenderer: string;
	/** Linux: WebKit animated wheel scrolling. */
	smoothScroll: boolean;
	/** Viewer editor: run the project's Prettier before each save. */
	formatOnSave: boolean;
};

export type LiveStatus = 'connecting' | 'running' | 'stopped' | 'error';

export type StatusEvent = { name: string; status: LiveStatus; message?: string };
export type PtySize = { cols: number; rows: number };
/** `ptySize` is the PTY size the view's layout describes (null before the first). */
export type ViewEvent = { name: string; view: SessionView; ptySize: PtySize | null };
export type FocusTargetEvent = { name: string; workspaceId: string; paneId: string };
/** `path` is the checkout path given to `watchHeads`; `branch` is null when detached. */
export type BranchChangedEvent = { path: string; branch: string | null };

export const listSessions = () => invoke<SessionInfo[]>('list_sessions');
/** Runs herdr's official installer when herdr is missing. */
export const installHerdr = () => invoke<void>('install_herdr');
export const loadPersisted = () => invoke<Persisted>('load_persisted');
export const appRestart = () => invoke<null>('app_restart');
export const autostartGet = () => invoke<boolean>('autostart_get');
export const autostartSet = (enabled: boolean) => invoke<boolean>('autostart_set', { enabled });
export const setSmoothScroll = (enabled: boolean) => invoke<null>('set_smooth_scroll', { enabled });
export const trayRenderMode = (mode: string) => invoke<null>('tray_render_mode', { mode });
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
export const completeDirs = (input: string) => invoke<string[]>('complete_dirs', { input });
export const stopSession = (name: string) => invoke<null>('stop_session', { name });
export const ptyWrite = (name: string, data: string) => invoke<null>('pty_write', { name, data });
export const ptyResize = (name: string, cols: number, rows: number) =>
	invoke<null>('pty_resize', { name, cols, rows });
export const herdrCall = <T = unknown>(name: string, method: string, params: unknown) =>
	invoke<T>('herdr_call', { name, method, params });
export const setActiveSession = (name: string | null) =>
	invoke<null>('set_active_session', { name });

export const gitBranch = (path: string) => invoke<string | null>('git_branch', { path });
export const gitDirty = (path: string) => invoke<boolean>('git_dirty', { path });
/** Replaces the watched checkouts; their HEAD changes arrive via `onBranchChanged`. */
export const watchHeads = (paths: string[]) => invoke<null>('watch_heads', { paths });

/** Opens a space folder (or a path inside it) with the default app; other paths are refused. */
export const openPath = (path: string) => invoke<null>('open_path', { path });
/** Shows a space folder (or a path inside it) in the file manager; other paths are refused. */
export const revealPath = (path: string) => invoke<null>('reveal_path', { path });
export const remindersList = () => invoke<Reminder[]>('reminders_list');
export const reminderAdd = (at: string, message: string, title?: string) =>
	invoke<Reminder>('reminder_add', { at, message, title: title || null });
export const reminderCancel = (id: string) => invoke<null>('reminder_cancel', { id });
export const reminderSnooze = (id: string, minutes: number) =>
	invoke<null>('reminder_snooze', { id, minutes });
export const reminderComplete = (id: string) => invoke<null>('reminder_complete', { id });
export const reminderReschedule = (id: string, at: string) =>
	invoke<null>('reminder_reschedule', { id, at });

export const inboxList = () => invoke<{ version: number; entries: InboxEntry[] }>('inbox_list');
/** `null` marks everything read; resolves to how many entries changed. */
export const inboxMarkRead = (ids: string[] | null) => invoke<number>('inbox_mark_read', { ids });
export const inboxMarkUnread = (ids: string[]) => invoke<number>('inbox_mark_unread', { ids });
export const inboxDelete = (ids: string[]) => invoke<number>('inbox_delete', { ids });
export const inboxClear = () => invoke<null>('inbox_clear');
export const onInboxChanged = (
	cb: (e: { unread: number; added: InboxEntry | null }) => void
): Promise<UnlistenFn> =>
	listen<{ unread: number; added: InboxEntry | null }>('inbox-changed', (e) => cb(e.payload));

export const memoryStatus = () => invoke<MemoryStatus>('memory_status');
/** Tells the backend what the window shows, so the memory sampler skips unseen work. */
export type UiKey = 'visible' | 'queuePanel' | 'memoryTip';
export const uiState = (key: UiKey, on: boolean) => invoke<null>('ui_state', { key, on }).catch(() => null);
export const onMemorySample = (cb: (s: MemorySample) => void): Promise<UnlistenFn> =>
	listen<MemorySample>('memory-sample', (e) => cb(e.payload));

export type LimitAnswer = 'hold' | 'override' | { raise: Limits };
export const limitAnswer = (waiterId: string, answer: LimitAnswer) =>
	invoke<null>('limit_answer', { waiterId, answer });
export const limitsGet = () => invoke<Limits>('limits_get');
/** A heavy slot in use; `holder` is "dipegang: <cmd> (pid N)" when known and `session` the
 * herdr session of the caller (null when unknown). */
export type SlotHolder = { gate: string; slot: number; holder: string | null; session: string | null; pane: string | null };
export type GateUsage = { gate: string; inUse: number; slots: number };
export type LeaseInfo = {
	id: string;
	holder: { session: string; pane: string };
	acquiredMs: number;
	expiresMs: number;
} & ({ kind: 'slot'; gate: string; slot: number } | { kind: 'accounts'; accounts: Record<string, string> });
/** A command waiting for a slot; `position` is 1-based within the FIFO of its gate. */
export type WaiterView = { gate: string; holder: { session: string; pane: string } | null; position: number; sinceMs: number };
export type PoolUsage = { pool: string; inUse: number; total: number };
export type GateUsageView = {
	gates: GateUsage[];
	holders: SlotHolder[];
	leases: LeaseInfo[];
	waiters: WaiterView[];
	pools: PoolUsage[];
};
export const gateUsage = () => invoke<GateUsageView>('gate_usage');
export const onGateUsage = (cb: (v: GateUsageView) => void): Promise<UnlistenFn> =>
	listen<GateUsageView>('gate-usage', (e) => cb(e.payload));
export const limitsSet = (l: Limits) => invoke<null>('limits_set', { l });
export const onLimitReached = (cb: (e: LimitEvent) => void): Promise<UnlistenFn> =>
	listen<LimitEvent>('limit-reached', (e) => cb(e.payload));
export const onLimitCleared = (cb: (waiterId: string) => void): Promise<UnlistenFn> =>
	listen<{ waiterId: string }>('limit-cleared', (e) => cb(e.payload.waiterId));

export const queueList = () => invoke<QueueFile>('queue_list');
export const queueAdd = (spec: TaskSpec) => invoke<QueuedTask>('queue_add', { spec });
export const queueCancel = (id: string) => invoke<null>('queue_cancel', { id });
export const queuePause = (paused: boolean) => invoke<null>('queue_pause', { paused });
export const onQueueChanged = (cb: (q: QueueFile) => void): Promise<UnlistenFn> =>
	listen<QueueFile>('queue-changed', (e) => cb(e.payload));

export const onSessionView = (cb: (e: ViewEvent) => void): Promise<UnlistenFn> =>
	listen<ViewEvent>('session-view', (e) => cb(e.payload));
export const onSessionStatus = (cb: (e: StatusEvent) => void): Promise<UnlistenFn> =>
	listen<StatusEvent>('session-status', (e) => cb(e.payload));
export const onRemindersChanged = (cb: (list: Reminder[]) => void): Promise<UnlistenFn> =>
	listen<{ reminders: Reminder[] }>('reminders-changed', (e) => cb(e.payload.reminders));
export const onFocusTarget = (cb: (e: FocusTargetEvent) => void): Promise<UnlistenFn> =>
	listen<FocusTargetEvent>('focus-target', (e) => cb(e.payload));

/** An agent marked a favorite done (`mark_done`); the frontend stores it. */
export const onFavoriteDone = (cb: (p: { session: string; workspaceId: string }) => void): Promise<UnlistenFn> =>
	listen<{ session: string; workspaceId: string }>('favorite-done', (e) => cb(e.payload));

export const onMirrorLayout = (cb: () => void): Promise<UnlistenFn> =>
	listen('mirror-layout', () => cb());

/** Tray item "Pasang MCP…". */
export const onMcpInstallOpen = (cb: () => void): Promise<UnlistenFn> =>
	listen('mcp-install-open', () => cb());
export const mcpAgentsDetect = () => invoke<McpAgents>('mcp_agents_detect');
export const mcpAgentsApply = (changes: Change[]) => invoke<ChangeResult[]>('mcp_agents_apply', { changes });

export type PersonaSetting = { enabled: boolean; model: string };
export type ConfigDirSetting = { path: string; selected: boolean };
export type AssistantMode = 'pane' | 'subagent';
export type TeamSettings = {
	version: number;
	enabled: boolean;
	personas: Record<string, PersonaSetting>;
	assistantLimits: Record<string, number>;
	totalAssistants: number;
	teamLimit: number;
	manualSeniors: boolean;
	configDirs: ConfigDirSetting[];
	/** Keyed by main checkout path. */
	projectFiles: Record<string, string>;
	projectConfigDirs: Record<string, string>;
	/** Sparse: a field not listed runs as a pane. */
	assistantModes: Record<string, AssistantMode>;
	/** Targets a full-auto team may run without asking, keyed by main checkout path. */
	autoAllow?: Record<string, string[]>;
};
export type ConfigDir = {
	path: string;
	label: string;
	exists: boolean;
	source: 'default' | 'env' | 'found' | 'saved';
	selected: boolean;
};
export type PresetValues = {
	teamLimit: number;
	assistantLimits: Record<string, number>;
	totalAssistants: number;
	heavySlots: number;
	browserSlots: number;
	manualSeniors: boolean;
};
export type PersonaRow = {
	id: string;
	label: string;
	role: 'orchestrator' | 'senior' | 'assistant';
	field: string | null;
	senior: string | null;
};
export type TeamSettingsView = {
	settings: TeamSettings;
	heavySlots: number;
	browserSlots: number;
	totalMb: number | null;
	nominalGb: number | null;
	suggested: 'ringan' | 'sedang' | 'kuat';
	presets: Record<string, PresetValues>;
	configDirs: ConfigDir[];
	personas: PersonaRow[];
};
export type InstallItem = {
	dir: string;
	file: string;
	action: 'written' | 'removed' | 'unchanged' | 'foreign' | 'failed';
	message: string | null;
};
export type InstallReport = { items: InstallItem[] };
export type StudioCheck = { path: string | null; errors: string[]; warnings: string[] };

export type TeamKind = 'bebas' | 'epic' | 'bugfix';
export type MemberState = 'starting' | 'working' | 'review' | 'revision' | 'failed' | 'retired';
export type Member = {
	pane: string;
	workspaceId: string;
	persona: string;
	role: 'orchestrator' | 'senior' | 'assistant';
	field: string | null;
	parent: string | null;
	taskId: string | null;
	title: string | null;
	cwd: string;
	branch: string | null;
	state: MemberState;
	leaseIds: string[];
	createdMs: number;
	reportedMs: number | null;
	reportPath: string | null;
	currentTask?: string | null;
};
export type TeamMode = 'manual' | 'fullAuto';
export type ScopeKind = 'plans' | 'epic' | 'query';
export type ScopeReq = { kind: ScopeKind; source: string; qaCheckMin?: number | null };
export type ItemState = 'antre' | 'kerja' | 'nunggu_qa' | 'selesai' | 'buntu';
export type ScopeItem = {
	id: string;
	title: string;
	state: ItemState;
	note: string | null;
	commit: string | null;
	pr: string | null;
	qa: string | null;
	updatedMs: number;
};
export type AutoPolicy = {
	allow: string[];
	targets: string[];
	patterns: string[];
	makefile: string;
	makefileText: string;
	takenMs: number;
};
export type AutoRun = {
	scope: ScopeKind;
	source: string;
	items: ScopeItem[];
	itemsSet: boolean;
	qaCheckMin: number;
	lastQaCheckMs: number;
	finished: boolean;
	policy: AutoPolicy;
};
export type ApprovalKind = 'action' | 'decision' | 'makefileChanged';
export type ApprovalEntry = {
	id: string;
	session: string;
	team: string;
	pane: string;
	persona: string;
	kind: ApprovalKind;
	target: string | null;
	args: string[];
	summary: string;
	item: string | null;
	createdMs: number;
};
export type Team = {
	name: string;
	kind: TeamKind;
	mode: TeamMode;
	session: string;
	workspaceId: string;
	cwd: string;
	repo: string | null;
	configDir: string | null;
	resultsDir: string;
	createdMs: number;
	nextTask: number;
	closed: boolean;
	members: Member[];
	paused?: boolean;
	auto?: AutoRun | null;
	approvals?: ApprovalEntry[];
};
export type TeamsFile = { version: number; teams: Team[] };
export type NewTeam = {
	kind: TeamKind;
	epicKey: string | null;
	name?: string | null;
	seniors: string[];
	session: string;
	cwd: string;
	mode?: TeamMode;
	scope?: ScopeReq | null;
};
export type ModeResult = { team: Team; warnings: string[] };
export type AutoCheck = { blockers: string[]; targets: string[]; suggested: string[]; allow: string[] };

export const teamsList = () => invoke<TeamsFile>('teams_list');
export const teamCreate = (req: NewTeam) => invoke<Team>('team_create', { req });
export const teamClose = (session: string, name: string) => invoke<null>('team_close', { session, name });
export const teamSetMode = (session: string, name: string, mode: TeamMode, scope: ScopeReq | null = null) =>
	invoke<ModeResult>('team_set_mode', { session, name, mode, scope });
export const teamPause = (session: string, name: string) => invoke<Team>('team_pause', { session, name });
export const teamResume = (session: string, name: string) => invoke<Team>('team_resume', { session, name });
export const approvalsList = () => invoke<ApprovalEntry[]>('approvals_list');
export const approvalDecide = (id: string, approve: boolean, reason: string | null = null) =>
	invoke<null>('approval_decide', { id, approve, reason });
export const approvalDecideTeam = (session: string, team: string, approve: boolean) =>
	invoke<number>('approval_decide_team', { session, team, approve });
export const onApprovals = (cb: (v: { approvals: ApprovalEntry[] }) => void): Promise<UnlistenFn> =>
	listen<{ approvals: ApprovalEntry[] }>('approvals-changed', (e) => cb(e.payload));
export const teamAutoCheck = (cwd: string) => invoke<AutoCheck>('team_auto_check', { cwd });
export const onTeams = (cb: (v: { teams: Team[] }) => void): Promise<UnlistenFn> =>
	listen<{ teams: Team[] }>('teams-changed', (e) => cb(e.payload));

/** `from` and `to` are pane ids; `from` is `studio` for a message from Studio itself. */
export type TeamMessageEvent = {
	session: string;
	team: string;
	from: string;
	to: string;
	direction: 'tugas' | 'laporan' | 'pesan';
	task: string | null;
	atMs: number;
};
export const onTeamMessage = (cb: (e: TeamMessageEvent) => void): Promise<UnlistenFn> =>
	listen<TeamMessageEvent>('team-message', (e) => cb(e.payload));

export const teamSettingsGet = () => invoke<TeamSettingsView>('team_settings_get');
export const teamSettingsSave = (settings: TeamSettings, heavySlots: number, browserSlots: number) =>
	invoke<InstallReport>('team_settings_save', { settings, heavySlots, browserSlots });
/** An empty `path` searches from `repo`. */
export const studioCheck = (repo: string, path: string) =>
	invoke<StudioCheck>('studio_check', { repo, path: path.trim() === '' ? null : path });
export const onOpenSettings = (cb: () => void): Promise<UnlistenFn> => listen('open-settings', () => cb());
export const onRenderModePick = (cb: (mode: string) => void): Promise<UnlistenFn> =>
	listen<string>('render-mode-pick', (e) => cb(e.payload));

export const onBranchChanged = (cb: (e: BranchChangedEvent) => void): Promise<UnlistenFn> =>
	listen<BranchChangedEvent>('branch-changed', (e) => cb(e.payload));

/** Backend errors are plain strings; anything else is stringified. */
export function errorText(e: unknown): string {
	return typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
}

export const fsListDir = (root: string, rel: string, showIgnored: boolean) =>
	invoke<FsEntry[]>('fs_list_dir', { root, rel, showIgnored });
export const fsGitStatus = (root: string) => invoke<Record<string, GitMark>>('fs_git_status', { root });
export const fsRead = (root: string, rel: string) => invoke<FileContent>('fs_read', { root, rel });
/** `base` is the text the edit started from; a file changed since then comes back as a conflict (unless `force`). */
export const fsWrite = (root: string, rel: string, text: string, base: string, force = false) =>
	invoke<{ kind: 'saved' } | { kind: 'conflict'; disk: string }>('fs_write', { root, rel, text, base, force });
export const prettierAvailable = (root: string, rel: string) => invoke<boolean>('prettier_available', { root, rel });
export const prettierFormat = (root: string, rel: string, text: string) => invoke<string>('prettier_format', { root, rel, text });
/** Size and mtime per path, null when not a file inside the root; at most 64 paths. */
export const fsMeta = (root: string, rels: string[]) =>
	invoke<({ size: number; mtime: string } | null)[]>('fs_meta', { root, rels });
export const fsWatchSet = (root: string, files: string[], dirs: string[]) =>
	invoke<{ count: number; token: number }>('fs_watch_set', { root, files, dirs });
/** `token` from the set being undone; a newer set makes this a no-op. */
export const fsWatchClear = (token: number) => invoke<null>('fs_watch_clear', { token });
export const onFileChanged = (cb: (e: FileChangedEvent) => void): Promise<UnlistenFn> =>
	listen<FileChangedEvent>('file-changed', (e) => cb(e.payload));
export const onDirChanged = (cb: (e: DirChangedEvent) => void): Promise<UnlistenFn> =>
	listen<DirChangedEvent>('dir-changed', (e) => cb(e.payload));
export const fsListFiles = (root: string) =>
	invoke<{ files: string[]; truncated: boolean }>('fs_list_files', { root });

export const fsStat = (root: string, rel: string) => invoke<'file' | 'dir' | 'other'>('fs_stat', { root, rel });

/** Spreadsheets are converted in a sandboxed process on first open (up to 30 s): show
 *  "Membuka sheet…" while this is pending. */
export const tableOpen = (root: string, rel: string, sheet: number) =>
	invoke<TableMeta>('table_open', { root, rel, sheet });
/** Releases the cached file handles when the viewer closes. */
export const tableClose = (root: string, rel: string) => invoke<void>('table_close', { root, rel });
/** Limits: rows ≤ 500, cols ≤ 200; offsets past the end give an empty page. */
export const tablePage = (
	root: string,
	rel: string,
	view: TableViewReq,
	rowOffset: number,
	rowLimit: number,
	colOffset: number,
	colLimit: number
) => invoke<TablePage>('table_page', { root, rel, view, rowOffset, rowLimit, colOffset, colLimit });
/** `row` is the original record index, not the display row. */
export const tableCell = (root: string, rel: string, sheet: number, row: number, col: number) =>
	invoke<CellDetail>('table_cell', { root, rel, sheet, row, col });
export const tableSearch = (root: string, rel: string, view: TableViewReq, query: string) =>
	invoke<SearchHits>('table_search', { root, rel, view, query });
/** Inclusive display ranges; returns TSV. */
export const tableCopy = (
	root: string,
	rel: string,
	view: TableViewReq,
	rowFrom: number,
	rowTo: number,
	colFrom: number,
	colTo: number
) => invoke<string>('table_copy', { root, rel, view, rowFrom, rowTo, colFrom, colTo });
/** Original record indices of display rows `from..=to` (at most 100 000). */
export const tableOriginRows = (root: string, rel: string, view: TableViewReq, from: number, to: number) =>
	invoke<number[]>('table_origin_rows', { root, rel, view, from, to });

/** Each launcher resolves the path in the backend under the same root check as `fsRead`. */
async function launch(cmd: string, root: string, rel: string, fail: string) {
	try {
		await invoke<null>(cmd, { root, rel });
	} catch (e) {
		toast(cmd === 'fs_open_external' ? errorText(e) : `${fail}: ${errorText(e)}`);
	}
}
export async function openWithOtherApp(root: string, rel: string) {
	try {
		await invoke<null>('fs_open_default', { root, rel });
	} catch (e) {
		const msg = errorText(e);
		if (msg.startsWith('File ini bisa dieksekusi')) toast(msg, { label: 'Tampilkan di file manager', run: () => void revealInFileManager(root, rel) });
		else toast(`Gagal membuka file: ${msg}`);
	}
}
export const openInExternalEditor = (root: string, rel: string) => launch('fs_open_external', root, rel, 'Gagal membuka di editor');
export const revealInFileManager = (root: string, rel: string) => launch('fs_reveal', root, rel, 'Gagal menampilkan file');

/** Opens http(s) and mailto links in the system handler, never in the webview. */
export async function openExternal(url: string) {
	if (!isSafeExternal(url)) return toast('Link tidak didukung');
	try {
		await openUrl(url);
	} catch {
		toast('Gagal membuka link');
	}
}

/** Clipboard as the terminal paste sees it; a screenshot is saved as a PNG and given by path. */
export const clipboardPasteSnapshot = () =>
	invoke<{ files: string[]; text: string | null; image: string | null }>('clipboard_paste_snapshot');
