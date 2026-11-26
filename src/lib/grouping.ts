import type { Workspace } from "./types";

export type SpaceGroup = {
  key: string;
  name: string;
  main?: Workspace;
  worktrees: Workspace[];
  others: Workspace[];
};

export function groupSpaces(ws: Workspace[]): SpaceGroup[] {
  const repos = new Map<string, SpaceGroup>();
  const others: Workspace[] = [];
  for (const w of ws) {
    const wt = w.worktree;
    if (!wt) {
      others.push(w);
      continue;
    }
    let g = repos.get(wt.repoKey);
    if (!g) {
      g = { key: wt.repoKey, name: wt.repoName, worktrees: [], others: [] };
      repos.set(wt.repoKey, g);
    }
    if (wt.isLinkedWorktree) g.worktrees.push(w);
    else if (!g.main) g.main = w;
    else g.worktrees.push(w);
  }
  const groups = [...repos.values()];
  if (others.length) groups.push({ key: "", name: "Space lain", worktrees: [], others });
  return groups;
}
