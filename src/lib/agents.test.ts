import { expect, test } from 'vitest';
import { agentsNeedingYou, agentsNeedingYouIn, agentsWorking, agentsWorkingIn } from './agents';
import type { SessionView } from './types';

function view(name: string, workspaceId: string): SessionView {
	return {
		name,
		workspaces: [{ id: workspaceId, label: `space-${name}` }],
		panes: [{ id: `p-${name}`, workspaceId, agent: 'claude', agentStatus: 'working', title: 't' }]
	} as unknown as SessionView;
}

test('agentsWorkingIn keeps only the given session', () => {
	const views = [view('s1', 'w1'), view('s2', 'w2')];
	expect(agentsWorking(views).map((r) => r.session)).toEqual(['s1', 's2']);
	expect(agentsWorkingIn(views, 's2').map((r) => r.session)).toEqual(['s2']);
	expect(agentsWorkingIn(views, null)).toEqual([]);
});

test('agentsNeedingYouIn keeps only the given session', () => {
	const mk = (n: string) => {
		const v = view(n, `w-${n}`);
		(v.panes[0] as { agentStatus: string }).agentStatus = 'blocked';
		return v;
	};
	const views = [mk('s1'), mk('s2')];
	expect(agentsNeedingYou(views)).toHaveLength(2);
	expect(agentsNeedingYouIn(views, 's1').map((r) => r.session)).toEqual(['s1']);
	expect(agentsNeedingYouIn(views, null)).toEqual([]);
});
