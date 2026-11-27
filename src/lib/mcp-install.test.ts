import { describe, expect, test, vi } from 'vitest';
import {
	canToggle,
	initialChecked,
	mcpPaletteCommands,
	mergeChecked,
	planChanges,
	resultsById,
	showSnippet,
	STATUS_TEXT,
	type AgentState
} from './mcp-install';

const row = (id: string, status: AgentState['status']): AgentState => ({
	id,
	label: id,
	status,
	via: status === 'manual' || status === 'notFound' ? 'none' : 'cli',
	detail: '',
	snippet: '{}',
	error: null
});

const agents = [row('claude', 'installed'), row('codex', 'missing'), row('gemini', 'notFound'), row('amp', 'manual')];

describe('mcp install dialog', () => {
	test('status labels in Indonesian', () => {
		expect(agents.map((a) => STATUS_TEXT[a.status])).toEqual(['Terpasang', 'Belum', 'Tidak ditemukan', 'Perlu manual']);
	});

	test('checkbox starts at the installed state and only changeable rows toggle', () => {
		expect(initialChecked(agents)).toEqual({ claude: true, codex: false, gemini: false, amp: false });
		expect(agents.map((a) => canToggle(a))).toEqual([true, true, false, false]);
		expect(canToggle(agents[0], true)).toBe(true);
		expect(canToggle(agents[1], true)).toBe(false);
	});

	test('changes: install checked-not-installed, remove installed-unchecked', () => {
		expect(planChanges(agents, initialChecked(agents))).toEqual([]);
		const checked = { claude: false, codex: true, gemini: true, amp: true };
		expect(planChanges(agents, checked)).toEqual([
			{ id: 'claude', install: false },
			{ id: 'codex', install: true }
		]);
		// No command available: removals only.
		expect(planChanges(agents, checked, true)).toEqual([{ id: 'claude', install: false }]);
		// Missing key counts as unchecked.
		expect(planChanges(agents, {})).toEqual([{ id: 'claude', install: false }]);
	});

	test('snippet for manual rows and failed rows', () => {
		const r = resultsById([
			{ id: 'codex', ok: false, message: 'boom' },
			{ id: 'claude', ok: true, message: 'Berhasil' }
		]);
		expect(showSnippet(agents[3])).toBe(true);
		expect(showSnippet(agents[1], r.codex)).toBe(true);
		expect(showSnippet(agents[0], r.claude)).toBe(false);
		expect(showSnippet(agents[1])).toBe(false);
	});

	test('re-detect keeps choices only for unchanged rows', () => {
		const next = [row('claude', 'installed'), row('codex', 'installed'), row('gemini', 'missing'), row('amp', 'manual')];
		const merged = mergeChecked(agents, next, { claude: false, codex: false, gemini: true, amp: true });
		expect(merged).toEqual({ claude: false, codex: true, gemini: false, amp: false });
	});

	test('palette command opens the dialog', () => {
		const open = vi.fn();
		const [item] = mcpPaletteCommands(open);
		expect(item.title).toBe('Pasang MCP ke agent…');
		item.run();
		expect(open).toHaveBeenCalledOnce();
	});
});
