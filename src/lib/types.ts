export type AgentStatus = "idle" | "working" | "blocked" | "done" | "unknown";

export type WorktreeInfo = {
  checkoutPath: string;
  isLinkedWorktree: boolean;
  repoKey: string;
  repoName: string;
  repoRoot: string;
};

export type Workspace = {
  id: string;
  number: number;
  label: string;
  agentStatus: AgentStatus;
  activeTabId: string;
  focused: boolean;
  worktree: WorktreeInfo | null;
};

export type Tab = {
  id: string;
  workspaceId: string;
  label: string | null;
  number: number;
  paneCount: number;
};

export type Pane = {
  id: string;
  tabId: string;
  workspaceId: string;
  agent: string | null;
  agentStatus: AgentStatus;
  title: string | null;
  /** Name set with `pane.rename`; null when herdr names the pane itself. */
  label: string | null;
  focused: boolean;
  cwd: string | null;
  /** herdr's per-agent change counter; 0 for plain panes. */
  stateChangeSeq: number;
};

export type Rect = { x: number; y: number; width: number; height: number };

export type LayoutPane = { paneId: string; rect: Rect; focused: boolean };

export type SplitDirection = "right" | "down";

export type LayoutSplit = { id: string; direction: SplitDirection; ratio: number; rect: Rect };

/** Pane geometry of one tab, in herdr's coordinates. */
export type TabLayout = {
  tabId: string;
  workspaceId: string;
  area: Rect;
  panes: LayoutPane[];
  splits: LayoutSplit[];
  zoomed: boolean;
};

export type SessionView = {
  name: string;
  version: string | null;
  protocol: number;
  workspaces: Workspace[];
  tabs: Tab[];
  panes: Pane[];
  focusedWorkspaceId: string | null;
  focusedTabId: string | null;
  focusedPaneId: string | null;
  /** Equals `layout.area`. */
  layoutArea: Rect | null;
  /** Layout of the focused tab. */
  layout: TabLayout | null;
};

export type GitMark = 'M' | 'A' | 'U' | 'D' | 'R' | 'C';

export type FsEntry = {
  name: string;
  rel: string;
  isDir: boolean;
  ignored: boolean;
  hidden: boolean;
};

export type FileContent =
  | { kind: 'text'; text: string; truncated: boolean; size: number }
  | { kind: 'image'; mime: string; dataUrl: string; size: number }
  | { kind: 'binary'; size: number; reason?: string };

export type FileChangedEvent = { root: string; rel: string; kind: 'modified' | 'removed' };
export type DirChangedEvent = { root: string; rel: string };
