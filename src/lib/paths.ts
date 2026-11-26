import { scoreLower } from './fuzzy';
import type { SessionView, Workspace } from './types';

const SEP = /[\\/]/;

function graphemes(s: string): string[] {
  if (typeof Intl !== 'undefined' && 'Segmenter' in Intl) {
    const seg = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
    return Array.from(seg.segment(s), (x) => x.segment);
  }
  return Array.from(s);
}

const glen = (s: string) => graphemes(s).length;

function trimSep(p: string): string {
  const t = p.replace(/[\\/]+$/, '');
  return t === '' && p !== '' ? p.slice(0, 1) : t;
}

export function homeShort(path: string, home: string): string {
  const h = trimSep(home);
  if (!h) return path;
  const norm = (x: string) => x.replace(/\\/g, '/');
  const np = norm(path);
  const nh = norm(h);
  if (np === nh) return '~';
  if (np.startsWith(nh + '/')) return '~' + path.slice(h.length);
  return path;
}

export function middleEllipsis(path: string, maxChars: number): string {
  if (glen(path) <= maxChars) return path;
  const sep = path.match(SEP)?.[0] ?? '/';
  const segs = path.split(SEP);
  const last = segs[segs.length - 1];
  const lead = segs[0] + sep + '…' + sep;
  const leadLen = glen(lead);
  const lastLen = glen(last);
  if (segs.length < 3 || leadLen + lastLen > maxChars) {
    if (segs.length >= 2 && lastLen + 2 <= maxChars) return '…' + sep + last;
    const g = graphemes(last);
    return '…' + g.slice(Math.max(0, g.length - (maxChars - 1))).join('');
  }
  let tail = last;
  for (let i = segs.length - 2; i >= 1; i--) {
    const next = segs[i] + sep + tail;
    if (leadLen + glen(next) > maxChars) break;
    tail = next;
  }
  return lead + tail;
}

export function spaceRoot(ws: Workspace, view: SessionView): string | null {
  if (ws.worktree) return trimSep(ws.worktree.checkoutPath);
  const panes = view.panes.filter((p) => p.workspaceId === ws.id);
  const agent = panes.find((p) => p.tabId === ws.activeTabId && p.agent && p.cwd);
  const cwd = agent?.cwd ?? panes.find((p) => p.focused && p.cwd)?.cwd ?? null;
  return cwd ? trimSep(cwd) : null;
}

export function relTo(root: string, abs: string): string | null {
  const n = (s: string) => {
    const x = s.replace(/\\/g, '/').replace(/\/+$/, '');
    return /^[a-z]:/i.test(x) ? x[0].toLowerCase() + x.slice(1) : x;
  };
  const r = n(root);
  const a = n(abs);
  if (a === r) return '';
  if (a.startsWith(r + '/')) return a.slice(r.length + 1);
  return null;
}

const lowerCache = new WeakMap<string[], string[]>();

/**
 * Best `limit` paths for `query` by fuzzy score; ties go to the shorter path.
 * Lower-cased names are cached per `files` array, so keep the array stable.
 */
export function rankFiles(files: string[], query: string, limit: number): string[] {
  const q = query.replace(/\s+/g, '').toLowerCase();
  if (!q || limit <= 0) return [];
  let lower = lowerCache.get(files);
  if (!lower) {
    lower = files.map((f) => f.toLowerCase());
    lowerCache.set(files, lower);
  }
  const first = q[0];
  const last = q[q.length - 1];
  // Kept sorted best-first, at most `limit` long.
  const top: { i: number; s: number }[] = [];
  const better = (a: { i: number; s: number }, b: { i: number; s: number }) =>
    a.s !== b.s ? a.s > b.s : files[a.i].length !== files[b.i].length ? files[a.i].length < files[b.i].length : files[a.i] < files[b.i];
  for (let i = 0; i < files.length; i++) {
    const l = lower[i];
    if (l.indexOf(first) < 0 || l.lastIndexOf(last) < 0) continue;
    const s = scoreLower(q, files[i], l);
    if (s === null) continue;
    const hit = { i, s };
    if (top.length === limit && !better(hit, top[limit - 1])) continue;
    let at = top.length;
    while (at > 0 && better(hit, top[at - 1])) at--;
    top.splice(at, 0, hit);
    if (top.length > limit) top.pop();
  }
  return top.map((h) => files[h.i]);
}
