export type ViewerTab = {
  root: string;
  rel: string;
  mode: 'render' | 'source' | 'code' | 'image' | 'binary' | 'table';
  scroll: number;
  sent: [number, number][];
};
export type ViewerGroup = { tabs: ViewerTab[]; active: number };
export type ViewerState = {
  groups: ViewerGroup[];
  lastGroup: 0 | 1;
  split: 'row' | 'column';
  ratio: number;
};

export const EMPTY_VIEWER: ViewerState = Object.freeze({ groups: Object.freeze([]) as unknown as ViewerGroup[], lastGroup: 0, split: 'row', ratio: 0.5 });

/** Files shown as a table (virtual grid) instead of text. */
export const TABLE_EXT = /\.(csv|tsv|xlsx|xlsm|xls|ods)$/i;

/** `root`+`rel` keys of every table tab in any group, whatever its current mode. */
export function tableKeys(s: ViewerState): Set<string> {
  const keys = new Set<string>();
  for (const g of s.groups) for (const t of g.tabs) if (TABLE_EXT.test(t.rel)) keys.add(JSON.stringify([t.root, t.rel]));
  return keys;
}

/** Table files no longer open in any tab: their backend cache entry can be released. */
export function closedTables(prev: Set<string>, next: Set<string>): { root: string; rel: string }[] {
  return [...prev].filter((k) => !next.has(k)).map((k) => {
    const [root, rel] = JSON.parse(k) as [string, string];
    return { root, rel };
  });
}

/** Plain-text tables that can switch to the raw text view and back. */
export function isRawable(rel: string): boolean {
  return /\.(csv|tsv)$/i.test(rel);
}

function newTab(root: string, rel: string): ViewerTab {
  const mode = /\.(md|markdown)$/i.test(rel) ? 'render' : TABLE_EXT.test(rel) ? 'table' : 'code';
  return { root, rel, mode, scroll: 0, sent: [] };
}

function addTo(groups: ViewerGroup[], gi: number, root: string, rel: string, mode?: ViewerTab['mode']): ViewerGroup[] {
  const next = groups.map((g) => ({ ...g, tabs: [...g.tabs] }));
  if (!next[gi]) next[gi] = { tabs: [], active: 0 };
  const g = next[gi];
  const at = g.tabs.findIndex((t) => t.root === root && t.rel === rel);
  if (at >= 0) g.active = at;
  else {
    g.tabs.push(mode ? { ...newTab(root, rel), mode } : newTab(root, rel));
    g.active = g.tabs.length - 1;
  }
  return next;
}

export function openFile(s: ViewerState, root: string, rel: string, group?: 0 | 1): ViewerState {
  const gi = Math.min(group ?? s.lastGroup, s.groups.length) as 0 | 1;
  return { ...s, groups: addTo(s.groups, gi, root, rel), lastGroup: gi };
}

export function openOtherSide(s: ViewerState, group: 0 | 1, index: number): ViewerState {
  const tab = s.groups[group]?.tabs[index];
  if (!tab) return s;
  const other = (s.groups.length >= 2 ? 1 - group : 1) as 0 | 1;
  return { ...s, groups: addTo(s.groups, other, tab.root, tab.rel, tab.mode), lastGroup: other };
}

export function closeTab(s: ViewerState, group: 0 | 1, index: number): ViewerState {
  const g = s.groups[group];
  if (!g || !g.tabs[index]) return s;
  const tabs = g.tabs.filter((_, i) => i !== index);
  let groups: ViewerGroup[];
  if (tabs.length === 0) groups = s.groups.filter((_, i) => i !== group);
  else {
    const active = Math.min(g.active > index || (g.active === index && index === tabs.length) ? g.active - 1 : g.active, tabs.length - 1);
    groups = s.groups.map((x, i) => (i === group ? { tabs, active } : x));
  }
  const lastGroup = Math.min(s.lastGroup, Math.max(0, groups.length - 1)) as 0 | 1;
  return { ...s, groups, lastGroup };
}

export function toggleSplit(s: ViewerState): ViewerState {
  return { ...s, split: s.split === 'row' ? 'column' : 'row' };
}

export function setRatio(s: ViewerState, r: number): ViewerState {
  return { ...s, ratio: Number.isFinite(r) ? Math.min(0.8, Math.max(0.2, r)) : 0.5 };
}

export function activateTab(s: ViewerState, groupIdx: number, tabIdx: number): ViewerState {
  const g = s.groups[groupIdx];
  if (!g || !g.tabs[tabIdx]) return s;
  return {
    ...s,
    groups: s.groups.map((x, i) => (i === groupIdx ? { ...x, active: tabIdx } : x)),
    lastGroup: groupIdx as 0 | 1,
  };
}

export function focusGroup(s: ViewerState, groupIdx: number): ViewerState {
  if (!s.groups[groupIdx]) return s;
  return { ...s, lastGroup: groupIdx as 0 | 1 };
}

export function setScroll(s: ViewerState, group: number, index: number, scroll: number): ViewerState {
  const tab = s.groups[group]?.tabs[index];
  if (!tab || tab.scroll === scroll) return s;
  return {
    ...s,
    groups: s.groups.map((g, gi) =>
      gi === group ? { ...g, tabs: g.tabs.map((t, ti) => (ti === index ? { ...t, scroll } : t)) } : g
    ),
  };
}

export function setMode(s: ViewerState, group: number, index: number, mode: ViewerTab['mode']): ViewerState {
  const tab = s.groups[group]?.tabs[index];
  if (!tab || tab.mode === mode) return s;
  return {
    ...s,
    groups: s.groups.map((g, gi) =>
      gi === group ? { ...g, tabs: g.tabs.map((t, ti) => (ti === index ? { ...t, mode, scroll: (mode === 'table') !== (t.mode === 'table') ? 0 : t.scroll } : t)) } : g
    ),
  };
}

export const EDGE_ZONE = 48;

/** True when the point is in the drop strip on the far side of the viewer (right for rows, bottom for columns). */
export function inEdgeZone(x: number, y: number, w: number, h: number, split: 'row' | 'column'): boolean {
  if (x < 0 || y < 0 || x > w || y > h) return false;
  return split === 'row' ? w - x <= EDGE_ZONE : h - y <= EDGE_ZONE;
}

/** Ratio of the first group for a pointer at `pos` along a box of `size`. */
export function ratioAt(pos: number, size: number): number {
  return size > 0 ? pos / size : 0.5;
}

/** Marks `range` as sent on every open tab of that file (both groups); kept only while the tab is open. */
export function addSent(s: ViewerState, root: string, rel: string, range: [number, number]): ViewerState {
  let changed = false;
  const groups = s.groups.map((g) => ({
    ...g,
    tabs: g.tabs.map((t) => {
      if (t.root !== root || t.rel !== rel || t.sent.some(([a, b]) => a === range[0] && b === range[1])) return t;
      changed = true;
      return { ...t, sent: [...t.sent, range] };
    }),
  }));
  return changed ? { ...s, groups } : s;
}
