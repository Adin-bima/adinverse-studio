import { describe, expect, test } from 'vitest';
import { homeShort, middleEllipsis, rankFiles, relTo, spaceRoot } from './paths';
import type { SessionView, Workspace, Pane } from './types';

const p = '~/.herdr/sessions/hs-large/worktrees/repo-a/feature-b-bulk-select-dialog';
test('middle ellipsis keeps the tail', () => {
  expect(middleEllipsis(p, 48)).toBe('~/…/repo-a/feature-b-bulk-select-dialog');
  expect(middleEllipsis(p, 200)).toBe(p);
  expect(middleEllipsis('/a/' + 'x'.repeat(80), 20)).toBe('…' + 'x'.repeat(19));
});
test('homeShort', () => {
  expect(homeShort('/home/a/x', '/home/a')).toBe('~/x');
  expect(homeShort('/home/ab/x', '/home/a')).toBe('/home/ab/x');
});
test('relTo', () => {
  expect(relTo('/r', '/r/a/b.ts')).toBe('a/b.ts');
  expect(relTo('C:\\r', 'C:\\r\\a\\b.ts')).toBe('a/b.ts');
  expect(relTo('/r', '/rx/a')).toBeNull();
  expect(relTo('/r', '/r')).toBe('');
});
describe('spaceRoot', () => {
  const ws = (worktree: Workspace['worktree']): Workspace => ({ id: 'w', number: 1, label: '', agentStatus: 'idle', activeTabId: 't', focused: true, worktree });
  const pane = (o: Partial<Pane>): Pane => ({ id: 'p', tabId: 't', workspaceId: 'w', agent: null, agentStatus: 'idle', title: null, focused: false, cwd: null, ...o });
  const view = (panes: Pane[]) => ({ panes }) as SessionView;
  test('worktree wins', () => {
    expect(spaceRoot(ws({ checkoutPath: '/wt', isLinkedWorktree: true, repoKey: '', repoName: '', repoRoot: '' }), view([]))).toBe('/wt');
  });
  test('agent pane then focused', () => {
    const v = view([pane({ cwd: '/f', focused: true }), pane({ id: 'q', agent: 'claude', cwd: '/ag' })]);
    expect(spaceRoot(ws(null), v)).toBe('/ag');
    expect(spaceRoot(ws(null), view([pane({ cwd: '/f', focused: true })]))).toBe('/f');
    expect(spaceRoot(ws(null), view([]))).toBeNull();
  });
});
test('ellipsis never splits graphemes', () => {
  const emoji = '/a/' + '👨‍👩‍👧'.repeat(30);
  const out = middleEllipsis(emoji, 10);
  expect(out).toBe('…' + '👨‍👩‍👧'.repeat(9));
  const cjk = middleEllipsis('/a/b/' + '漢字'.repeat(20), 12);
  expect(cjk).toBe('…' + '字漢'.repeat(5) + '字');
});
test('windows separators', () => {
  const w = 'C:\\Users\\me\\.herdr\\worktrees\\repo-a\\fix-task';
  expect(middleEllipsis(w, 30)).toBe('C:\\…\\worktrees\\repo-a\\fix-task'.length <= 30 ? 'C:\\…\\worktrees\\repo-a\\fix-task' : '');
  expect(homeShort('C:\\Users\\me\\x', 'C:\\Users\\me\\')).toBe('~\\x');
  expect(homeShort('/home/a/x', '/home/a/')).toBe('~/x');
  expect(relTo('c:\\r', 'C:\\r\\a')).toBe('a');
});

test('rankFiles prefers word starts and short paths', () => {
  const files = ['src/lib/xmodx.ts', 'src/mod/x.ts', 'docs/readme.md'];
  expect(rankFiles(files, 'modx', 10)).toEqual(['src/mod/x.ts', 'src/lib/xmodx.ts']);
  expect(rankFiles(files, 'zzz', 10)).toEqual([]);
  expect(rankFiles(files, '', 2)).toEqual([]);
  expect(rankFiles(files, 'README', 10)).toEqual(['docs/readme.md']);
});
test('50k file names ranked under 50ms', () => {
  const files = Array.from({ length: 50_000 }, (_, i) => `src/mod${i % 300}/file-${i}.ts`);
  const t = performance.now();
  const r = rankFiles(files, 'mod12file9', 50);
  expect(performance.now() - t).toBeLessThan(50);
  expect(r.length).toBe(50);
});
