import type { FsEntry, GitMark } from './types';

export type TreeNode = FsEntry & { children?: TreeNode[] };
export type Row = {
  rel: string;
  name: string;
  depth: number;
  isDir: boolean;
  expanded: boolean;
  ignored: boolean;
  hidden: boolean;
};

const PRIORITY: GitMark[] = ['C', 'M', 'A', 'U', 'D', 'R'];
const rank = (m: GitMark) => {
  const i = PRIORITY.indexOf(m);
  return i < 0 ? PRIORITY.length : i;
};

export function dirMarks(marks: Record<string, GitMark>): Record<string, GitMark> {
  const out: Record<string, GitMark> = {};
  for (const [path, mark] of Object.entries(marks)) {
    const parts = path.split('/');
    for (let i = 1; i < parts.length; i++) {
      const dir = parts.slice(0, i).join('/');
      const cur = out[dir];
      if (!cur || rank(mark) < rank(cur)) out[dir] = mark;
    }
  }
  return out;
}

export function visibleRows(root: TreeNode, expanded: Set<string>): Row[] {
  const rows: Row[] = [];
  const walk = (nodes: TreeNode[], depth: number) => {
    for (const n of nodes) {
      const open = n.isDir && expanded.has(n.rel);
      rows.push({
        rel: n.rel,
        name: n.name,
        depth,
        isDir: n.isDir,
        expanded: open,
        ignored: n.ignored,
        hidden: n.hidden,
      });
      if (open && n.children) walk(n.children, depth + 1);
    }
  };
  walk(root.children ?? [], 0);
  return rows;
}

/**
 * Mark shown for a row: its own mark, else an untracked ancestor (git lists
 * a new folder once), else for folders the strongest mark inside.
 */
export function markOf(
  rel: string,
  isDir: boolean,
  marks: Record<string, GitMark>,
  dm: Record<string, GitMark>,
): GitMark | undefined {
  const own = marks[rel];
  if (own) return own;
  let cur = rel;
  for (let i = cur.lastIndexOf('/'); i > 0; i = cur.lastIndexOf('/')) {
    cur = cur.slice(0, i);
    if (marks[cur] === 'U') return 'U';
  }
  if (marks[''] === 'U') return 'U';
  return isDir ? dm[rel] : undefined;
}

/**
 * Watch token to keep after a `fs_watch_set` resolves. Sets can resolve out of order; only the
 * newest (largest) token can clear the watch later, so an older one never replaces it.
 */
export function newerToken(kept: number | null, token: number): number {
	return kept === null || token > kept ? token : kept;
}
