import { expect, test } from "vitest";
import { groupSpaces } from "./grouping";
import { filterGroups } from "./search";
import type { SessionView, Workspace } from "./types";

const ws = (id: string): Workspace => ({
  id, number: 1, label: id, agentStatus: "unknown", activeTabId: `${id}:t`, focused: false,
  worktree: { checkoutPath: `/r/${id}`, isLinkedWorktree: true, repoKey: "k", repoName: "r", repoRoot: "/r" },
});
const list = [ws("one"), ws("two")];
const view = { name: "s", workspaces: list, panes: [], tabs: [] } as unknown as SessionView;

test("search matches branch name", () => {
  const groups = groupSpaces(list);
  const branches = { "/r/one": "feat/p1-foundation", "/r/two": null };
  const r = filterGroups(groups, "p1-found", view, branches);
  expect(r.flatMap((g) => g.worktrees.map((w) => w.id))).toEqual(["one"]);
  expect(filterGroups(groups, "p1-found", view)).toEqual([]);
});
