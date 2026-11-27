import { expect, test } from 'vitest';
import { EMPTY_VIEWER as EMPTY, EMPTY_VIEWER, closeTab, isRawable, openFile, openOtherSide, setMode, setRatio, setScroll, toggleSplit } from './viewer-state';
import * as viewerTables from './viewer-state';

test('open, other side, close', () => {
  let s = openFile(EMPTY, '/r', 'README.md');
  expect(s.groups[0].tabs[0].mode).toBe('render');
  s = openOtherSide(s, 0, 0);
  expect(s.groups).toHaveLength(2);
  expect(s.groups[1].tabs[0].rel).toBe('README.md');
  s = openFile(s, '/r', 'a.ts');
  expect(s.groups[s.lastGroup].tabs.map((t) => t.rel)).toContain('a.ts');
  s = closeTab(closeTab(s, 1, 0), 1, 0);
  expect(s.groups).toHaveLength(1);
  expect(closeTab(s, 0, 0).groups).toHaveLength(0);
});
test('max two groups', () => {
  expect(openOtherSide(openOtherSide(openFile(EMPTY, '/r', 'a'), 0, 0), 1, 0).groups).toHaveLength(2);
});
test('reopen activates, no duplicate', () => {
  let s = openFile(openFile(EMPTY, '/r', 'a.ts'), '/r', 'b.ts');
  s = openFile(s, '/r', 'a.ts');
  expect(s.groups[0].tabs).toHaveLength(2);
  expect(s.groups[0].active).toBe(0);
});
test('split + ratio', () => {
  expect(toggleSplit(EMPTY).split).toBe('column');
  expect(setRatio(EMPTY, 0.05).ratio).toBe(0.2);
  expect(setRatio(EMPTY, 0.95).ratio).toBe(0.8);
});
import { activateTab, focusGroup, inEdgeZone, ratioAt } from './viewer-state';
test('activateTab/focusGroup set lastGroup', () => {
  let s = openOtherSide(openFile(openFile(EMPTY, '/r', 'a'), '/r', 'b'), 0, 0);
  s = focusGroup(s, 0);
  expect(openFile(s, '/r', 'c').groups[0].tabs.map((t) => t.rel)).toContain('c');
  s = activateTab(s, 1, 0);
  expect(s.lastGroup).toBe(1);
  expect(activateTab(s, 0, 0).groups[0].active).toBe(0);
  expect(focusGroup(s, 5)).toBe(s);
});
test('other side carries mode; close keeps active sane', () => {
  let s = openFile(EMPTY, '/r', 'a.md');
  s.groups[0].tabs[0].mode = 'source';
  expect(openOtherSide(s, 0, 0).groups[1].tabs[0].mode).toBe('source');
  s = openFile(openFile(openFile(EMPTY, '/r', 'a'), '/r', 'b'), '/r', 'c');
  expect(closeTab(s, 0, 2).groups[0].active).toBe(1);
  expect(closeTab(s, 0, 0).groups[0].active).toBe(1);
});
test('EMPTY frozen', () => { expect(Object.isFrozen(EMPTY)).toBe(true); });

test('setScroll stores scroll on one tab only', () => {
  const s = openFile(openFile(EMPTY, '/r', 'a.ts'), '/r', 'b.ts');
  const n = setScroll(s, 0, 0, 120);
  expect(n.groups[0].tabs[0].scroll).toBe(120);
  expect(n.groups[0].tabs[1].scroll).toBe(0);
  expect(setScroll(n, 0, 0, 120)).toBe(n);
});

test('setMode switches render/source for one tab', () => {
  let s = openFile(EMPTY, '/r', 'README.md');
  s = setMode(s, 0, 0, 'source');
  expect(s.groups[0].tabs[0].mode).toBe('source');
  expect(setMode(s, 0, 5, 'render')).toBe(s);
  expect(setMode(s, 0, 0, 'source')).toBe(s);
});

test('last active group receives files from the tree', () => {
  let s = openOtherSide(openFile(EMPTY, '/r', 'a.md'), 0, 0);
  s = focusGroup(s, 0); s = openFile(s, '/r', 'b.ts');
  expect(s.groups[0].tabs.map(t => t.rel)).toEqual(['a.md', 'b.ts']);
});
test('same file in two groups keeps separate scroll', () => {
  let s = openOtherSide(openFile(EMPTY, '/r', 'a.md'), 0, 0);
  s = setScroll(s, 0, 0, 120); expect(s.groups[1].tabs[0].scroll).toBe(0);
});
test('edge drop zone is 48px on the far side', () => {
  expect(inEdgeZone(560, 100, 600, 400, 'row')).toBe(true);
  expect(inEdgeZone(500, 100, 600, 400, 'row')).toBe(false);
  expect(inEdgeZone(100, 380, 600, 400, 'column')).toBe(true);
  expect(inEdgeZone(100, 300, 600, 400, 'column')).toBe(false);
  expect(inEdgeZone(700, 100, 600, 400, 'row')).toBe(false);
});
test('ratioAt maps pointer to a fraction', () => {
  expect(ratioAt(150, 600)).toBe(0.25);
  expect(ratioAt(10, 0)).toBe(0.5);
});
test('setRatio falls back to 0.5 on bad numbers', () => {
  expect(setRatio(EMPTY, NaN).ratio).toBe(0.5);
  expect(setRatio(EMPTY, Infinity).ratio).toBe(0.5);
});

import { addSent } from './viewer-state';
test('addSent records a range on that tab only', () => {
  let s = openFile(EMPTY, '/r', 'a.ts');
  s = openFile(s, '/r', 'b.ts');
  const t = addSent(s, '/r', 'a.ts', [2, 4]);
  expect(t.groups[0].tabs[0].sent).toEqual([[2, 4]]);
  expect(t.groups[0].tabs[1].sent).toEqual([]);
  expect(addSent(t, '/r', 'a.ts', [2, 4])).toBe(t);
  expect(addSent(t, '/r', 'zz.ts', [1, 1])).toBe(t);
});

test('table files open in table mode; raw toggle only for csv/tsv', () => {
  const s = openFile(EMPTY_VIEWER, '/r', 'data/laporan.xlsx');
  expect(s.groups[0].tabs[0].mode).toBe('table');
  expect(openFile(EMPTY_VIEWER, '/r', 'a.TSV').groups[0].tabs[0].mode).toBe('table');
  expect([isRawable('a.csv'), isRawable('a.tsv'), isRawable('a.ods')]).toEqual([true, true, false]);
});

test('switching to or from table mode resets scroll', () => {
  let s = openFile(EMPTY, '/r', 'a.csv');
  s = setScroll(s, 0, 0, 500);
  s = setMode(s, 0, 0, 'code');
  expect(s.groups[0].tabs[0].scroll).toBe(0);
  s = setScroll(s, 0, 0, 90);
  s = setMode(s, 0, 0, 'table');
  expect(s.groups[0].tabs[0].scroll).toBe(0);
  let m = openFile(EMPTY, '/r', 'README.md');
  m = setScroll(m, 0, 0, 40);
  expect(setMode(m, 0, 0, 'source').groups[0].tabs[0].scroll).toBe(40);
});

test('table cache is released only when no tab shows the file', () => {
  const { closedTables, tableKeys } = viewerTables;
  let s = openFile(EMPTY_VIEWER, '/r', 'a.csv');
  s = openFile(s, '/r', 'b.md');
  s = openOtherSide(s, 0, 0);
  const both = tableKeys(s);
  expect([...both]).toEqual([JSON.stringify(['/r', 'a.csv'])]);
  const raw = setMode(s, 0, 0, 'code');
  expect(closedTables(both, tableKeys(raw))).toEqual([]);
  const oneSide = closeTab(s, 1, 0);
  expect(closedTables(both, tableKeys(oneSide))).toEqual([]);
  const gone = closeTab(oneSide, 0, 0);
  expect(closedTables(both, tableKeys(gone))).toEqual([{ root: '/r', rel: 'a.csv' }]);
});
