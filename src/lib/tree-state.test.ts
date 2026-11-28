import { expect, test } from 'vitest';
import { dirMarks, forcedChain, listsForced, markOf, newerToken, visibleRows, withForced, type TreeNode } from './tree-state';

test('folder inherits strongest mark', () => {
  expect(dirMarks({ 'src/a.ts': 'M', 'src/b.ts': 'U', 'docs/x.md': 'A' })).toMatchObject({ src: 'M', docs: 'A' });
  expect(dirMarks({ 'a/b/c.ts': 'A' })).toEqual({ a: 'A', 'a/b': 'A' });
});
const n = (rel: string, isDir: boolean, children?: TreeNode[]): TreeNode => ({ name: rel.split('/').pop()!, rel, isDir, ignored: false, hidden: false, children });
test('visibleRows flattens expanded only', () => {
  const root = n('', true, [n('src', true, [n('src/a.ts', false)]), n('b.md', false)]);
  expect(visibleRows(root, new Set()).map((r) => r.rel)).toEqual(['src', 'b.md']);
  const rows = visibleRows(root, new Set(['src']));
  expect(rows.map((r) => [r.rel, r.depth])).toEqual([['src', 0], ['src/a.ts', 1], ['b.md', 0]]);
  expect(rows[0].expanded).toBe(true);
});
test('unknown mark ranks lowest', () => {
  expect(dirMarks({ 'a/x': 'D', 'a/y': '?' as never })).toEqual({ a: 'D' });
});
test('markOf: own mark, untracked ancestor, folder aggregate', () => {
  const marks = { 'src/a.ts': 'M', 'new': 'U' } as const;
  const dm = dirMarks(marks);
  expect(markOf('src/a.ts', false, marks, dm)).toBe('M');
  expect(markOf('new/deep/x.ts', false, marks, dm)).toBe('U');
  expect(markOf('src', true, marks, dm)).toBe('M');
  expect(markOf('docs/x.md', false, marks, dm)).toBeUndefined();
  expect(markOf('x.ts', false, { '': 'U' }, {})).toBe('U');
});

test('newerToken keeps the largest watch token', () => {
  expect(newerToken(null, 3)).toBe(3);
  expect(newerToken(3, 5)).toBe(5);
  expect(newerToken(5, 3)).toBe(5);
});

test('a hidden path revealed from the terminal is shown alone, marked ignored', () => {
  expect(forcedChain('.superpowers/sdd/x.md')).toEqual(['.superpowers', '.superpowers/sdd', '.superpowers/sdd/x.md']);
  expect(forcedChain('')).toEqual([]);
  const forced = new Set(forcedChain('.superpowers/sdd'));
  expect(listsForced('', forced)).toBe(true);
  expect(listsForced('.superpowers', forced)).toBe(true);
  expect(listsForced('.superpowers/sdd', forced)).toBe(false);
  expect(listsForced('src', forced)).toBe(false);
  const e = (rel: string, ignored: boolean, isDir = true) => ({ name: rel.split('/').pop()!, rel, isDir, ignored, hidden: rel.startsWith('.') });
  const full = [e('.git', true), e('.superpowers', true), e('src', false), e('node_modules', true), e('a.ts', false, false)];
  expect(withForced(full, forced).map((x) => x.rel)).toEqual(['.superpowers', 'src', 'a.ts']);
  expect(withForced(full, forced)[0].ignored).toBe(true);
});

test('visibleRows carries the link flag of a row', () => {
  const link: TreeNode = { ...n('lnk', true), isLink: true };
  const rows = visibleRows({ ...n('', true), children: [link, n('b.ts', false)] }, new Set());
  expect(rows.map((r) => r.isLink)).toEqual([true, undefined]);
});
