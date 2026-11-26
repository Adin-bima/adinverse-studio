import type { Pane, SessionView, Workspace } from "./types";

function agentTitle(panes: Pane[]): string | undefined {
  return panes.find((p) => p.agent && p.title)?.title ?? undefined;
}

export function spaceDescription(ws: Workspace, view: SessionView): string {
  const inSpace = view.panes.filter((p) => p.workspaceId === ws.id);
  const inActiveTab = inSpace.filter((p) => p.tabId === ws.activeTabId);
  return agentTitle(inActiveTab) ?? agentTitle(inSpace) ?? ws.label;
}
