import { spaceDescription } from "./describe";
import type { AgentStatus, SessionView } from "./types";

export type AgentRow = {
  session: string;
  workspaceId: string;
  paneId: string;
  description: string;
  spaceName: string;
};

function rows(views: SessionView[], status: AgentStatus): AgentRow[] {
  const out: AgentRow[] = [];
  for (const v of views) {
    for (const p of v.panes) {
      if (!p.agent || p.agentStatus !== status) continue;
      const ws = v.workspaces.find((w) => w.id === p.workspaceId);
      if (!ws) continue;
      out.push({
        session: v.name,
        workspaceId: ws.id,
        paneId: p.id,
        description: p.title || spaceDescription(ws, v),
        spaceName: ws.label,
      });
    }
  }
  return out;
}

export const agentsNeedingYou = (views: SessionView[]): AgentRow[] => rows(views, "blocked");
export const agentsWorking = (views: SessionView[]): AgentRow[] => rows(views, "working");
