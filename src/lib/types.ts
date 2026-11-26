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
  focused: boolean;
  cwd: string | null;
};

export type Rect = { x: number; y: number; width: number; height: number };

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
  layoutArea: Rect | null;
};
