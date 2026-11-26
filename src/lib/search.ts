import { spaceDescription } from "./describe";
import type { SpaceGroup } from "./grouping";
import type { SessionView, Workspace } from "./types";

function basename(path: string): string {
  return path.replace(/\/+$/, "").split("/").pop() ?? "";
}

export function filterGroups(
  groups: SpaceGroup[],
  query: string,
  view: SessionView,
  branches: Record<string, string | null> = {}
): SpaceGroup[] {
  const q = query.trim().toLowerCase();
  if (!q) return groups;
  const hit = (w: Workspace) =>
    w.label.toLowerCase().includes(q) ||
    (w.worktree != null && basename(w.worktree.checkoutPath).toLowerCase().includes(q)) ||
    spaceDescription(w, view).toLowerCase().includes(q) ||
    (w.worktree != null && (branches[w.worktree.checkoutPath] ?? "").toLowerCase().includes(q));
  const out: SpaceGroup[] = [];
  for (const g of groups) {
    const main = g.main && hit(g.main) ? g.main : undefined;
    const worktrees = g.worktrees.filter(hit);
    const others = g.others.filter(hit);
    if (main || worktrees.length || others.length) out.push({ ...g, main, worktrees, others });
  }
  return out;
}
