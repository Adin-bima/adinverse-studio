import { describe, expect, test } from "vitest";
import fixture from "./fixtures/view_large.json";
import { agentsNeedingYou, agentsWorking } from "./agents";
import { spaceDescription } from "./describe";
import { groupSpaces } from "./grouping";
import { filterGroups } from "./search";
import type { Pane, SessionView, Workspace } from "./types";

const view = fixture as unknown as SessionView;

const wt = (id: string, repoKey: string, linked: boolean, label = id): Workspace => ({
  id, number: 1, label, agentStatus: "unknown", activeTabId: `${id}:t1`, focused: false,
  worktree: { checkoutPath: `/r/${id}`, isLinkedWorktree: linked, repoKey, repoName: "r", repoRoot: "/r" },
});
const pane = (ws: Workspace, over: Partial<Pane>): Pane => ({
  id: `${ws.id}:p1`, tabId: ws.activeTabId, workspaceId: ws.id, agent: "claude",
  agentStatus: "idle", title: null, label: null, focused: false, cwd: null, stateChangeSeq: 0, ...over,
});
const mk = (name: string, workspaces: Workspace[], panes: Pane[]): SessionView => ({
  ...view, name, workspaces, panes, tabs: [],
});

describe("grouping", () => {
  test("groups worktrees under repo, main first, non-git last", () => {
    const g = groupSpaces(view.workspaces);
    const ar = g.find((x) => x.name === "repo-a")!;
    expect(ar.main?.worktree?.isLinkedWorktree).toBe(false);
    expect(ar.worktrees.length).toBe(5);
    expect(ar.worktrees.every((w) => w.worktree!.isLinkedWorktree)).toBe(true);
    expect(g.at(-1)!.name).toBe("Space lain");
    expect(g.at(-1)!.key).toBe("");
    expect(g.at(-1)!.others.length).toBe(61);
  });
  test("repo group without main checkout still exists", () => {
    const g = groupSpaces([wt("a", "/r/.git", true), wt("b", "/r/.git", true)]);
    expect(g[0].main).toBeUndefined();
    expect(g[0].worktrees).toHaveLength(2);
  });
  test("group order follows first appearance", () => {
    const g = groupSpaces([wt("a", "k2", false), wt("b", "k1", false), wt("c", "k2", true)]);
    expect(g.map((x) => x.key)).toEqual(["k2", "k1"]);
  });
});

describe("search", () => {
  const many = (): SessionView => {
    const workspaces: Workspace[] = [];
    const panes: Pane[] = [];
    for (let i = 0; i < 3; i++) {
      for (const w of view.workspaces) workspaces.push({ ...w, id: `${w.id}-${i}`, activeTabId: `${w.activeTabId}-${i}` });
      for (const p of view.panes)
        panes.push({ ...p, id: `${p.id}-${i}`, workspaceId: `${p.workspaceId}-${i}`, tabId: `${p.tabId}-${i}` });
    }
    return { ...view, workspaces, panes };
  };
  test("matches checkout basename, 150+ spaces under 20ms", () => {
    const big = many();
    expect(big.workspaces.length).toBeGreaterThanOrEqual(150);
    const groups = groupSpaces(big.workspaces);
    const t = performance.now();
    const r = filterGroups(groups, "feature-3-slug3", big);
    expect(performance.now() - t).toBeLessThan(20);
    const hits = r.flatMap((x) => x.worktrees);
    expect(hits.length).toBe(3);
    expect(hits[0].worktree!.checkoutPath.endsWith("feature-3-slug3")).toBe(true);
  });
  test("matches description, case-insensitive; empty groups dropped", () => {
    const groups = groupSpaces(view.workspaces);
    const r = filterGroups(groups, "SESSION NOTE 1 IMPORT", view);
    expect(r.length).toBeGreaterThan(0);
    expect(r.every((g) => g.main || g.worktrees.length || g.others.length)).toBe(true);
    expect(filterGroups(groups, "zzz-no-match", view)).toEqual([]);
  });
  test("empty query returns groups as is", () => {
    const groups = groupSpaces(view.workspaces);
    expect(filterGroups(groups, "", view)).toBe(groups);
  });
});

describe("description", () => {
  test("uses agent title, else herdr label verbatim", () => {
    const w = wt("a", "k", false, "Task 34 Dragging option in the system list…");
    expect(spaceDescription(w, mk("s", [w], [pane(w, { title: "Progres laporan" })]))).toBe("Progres laporan");
    expect(spaceDescription(w, mk("s", [w], []))).toBe("Task 34 Dragging option in the system list…");
    const real = view.workspaces.find((x) => x.label.startsWith("Task 34 Dragging"))!;
    expect(spaceDescription(real, { ...view, panes: [] })).toBe("Task 34 Dragging option in the system list…");
  });
  test("active tab agent wins over other tab", () => {
    const w = wt("a", "k", false);
    const other = pane(w, { id: "a:p9", tabId: "a:t2", title: "other tab" });
    const active = pane(w, { title: "active tab" });
    expect(spaceDescription(w, mk("s", [w], [other, active]))).toBe("active tab");
    expect(spaceDescription(w, mk("s", [w], [other]))).toBe("other tab");
  });
});

describe("agent lists", () => {
  test("blocked go to needing-you, working to working", () => {
    const a = wt("a", "k", false, "Space A");
    const b = wt("b", "k", false, "Space B");
    const v1 = mk("s1", [a], [pane(a, { agentStatus: "blocked", title: "needs input" })]);
    const v2 = mk("s2", [b], [pane(b, { agentStatus: "working", title: "busy" })]);
    expect(agentsNeedingYou([v1, v2])).toEqual([
      { session: "s1", workspaceId: "a", paneId: "a:p1", description: "needs input", spaceName: "Space A" },
    ]);
    expect(agentsWorking([v1, v2])).toEqual([
      { session: "s2", workspaceId: "b", paneId: "b:p1", description: "busy", spaceName: "Space B" },
    ]);
  });
});
