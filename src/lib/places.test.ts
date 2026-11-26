import { expect, test } from 'vitest';
import { placeMatches } from './places';
import type { SessionView, Workspace } from './types';

const plain: Workspace = {
	id: 'w1', number: 1, label: 'l', agentStatus: 'idle', activeTabId: 'w1:t', focused: false, worktree: null
};
const checkout = (path: string): Workspace => ({
	...plain,
	worktree: { checkoutPath: path, isLinkedWorktree: true, repoKey: 'k', repoName: 'k', repoRoot: '/r' }
});
const view = (...cwds: string[]) =>
	({
		workspaces: [plain],
		panes: cwds.map((cwd, i) => ({
			id: `w1:p${i}`, tabId: 'w1:t', workspaceId: 'w1', agent: null, agentStatus: 'unknown',
			title: null, label: null, focused: i === 0, cwd, stateChangeSeq: 0
		})),
		focusedPaneId: 'w1:p0'
	}) as unknown as SessionView;

test('a plain space matches only when a pane folder is exactly the saved folder', () => {
	expect(placeMatches('/home/u/proj', view('/srv/x', '/home/u/proj'), plain)).toBe(true);
	expect(placeMatches('/home/u/proj', view('/home/u/proj/src'), plain)).toBe(false);
	expect(placeMatches('/home/u/proj/src', view('/home/u/proj'), plain)).toBe(false);
	expect(placeMatches('/home/u/proj', view('/home/u/project'), plain)).toBe(false);
});

test('a space saved at $HOME does not match every space under $HOME', () => {
	expect(placeMatches('/home/u', view('/home/u/proj'), plain)).toBe(false);
	expect(placeMatches('/home/u', view('/home/u'), plain)).toBe(true);
	expect(placeMatches('/home/u/proj', view('/home/u'), plain)).toBe(false);
});

test('without any pane folder a plain space still matches (transient view)', () => {
	expect(placeMatches('/home/u/proj', view(), plain)).toBe(true);
});

test('a checkout must match its checkout path exactly, whatever the panes', () => {
	expect(placeMatches('/r/wt', view('/elsewhere'), checkout('/r/wt'))).toBe(true);
	expect(placeMatches('/r/wt', view('/r/wt'), checkout('/r/wt/sub'))).toBe(false);
	expect(placeMatches('/r', view('/r'), checkout('/r/wt'))).toBe(false);
});
