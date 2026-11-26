import { describe, expect, it } from 'vitest';
import {
	foregroundTakesMouse,
	isMenuKey,
	isPlainShell,
	moveDestination,
	paneRenameChange,
	pasteData,
	readText
} from './pane-actions';
import type { Pane } from './types';

const pane: Pane = {
	id: 'w1:p2',
	tabId: 'w1:t1',
	workspaceId: 'w1',
	agent: null,
	agentStatus: 'idle',
	title: null,
	label: null,
	focused: true,
	cwd: null,
	stateChangeSeq: 0
};

describe('pane actions', () => {
	it('paste wraps in bracketed paste only when the mode is on', () => {
		expect(pasteData('a\nb', false)).toBe('a\rb');
		expect(pasteData('a\r\nb', true)).toBe('\x1b[200~a\rb\x1b[201~');
		// An end marker inside the text cannot end the paste early.
		expect(pasteData('x\x1b[201~y', true)).toBe('\x1b[200~xy\x1b[201~');
	});

	it('reads the text of a pane.read result', () => {
		expect(readText({ type: 'pane_read', read: { text: 'hi' } })).toBe('hi');
		expect(readText({ text: 'yo' })).toBe('yo');
		expect(readText('raw')).toBe('raw');
		expect(readText(null)).toBe('');
	});

	it('move menu ids to pane.move destinations', () => {
		expect(moveDestination('move:tab:w1:t2', pane)).toEqual({
			type: 'tab',
			tab_id: 'w1:t2',
			split: 'right'
		});
		expect(moveDestination('move:newTab', pane)).toEqual({ type: 'new_tab', workspace_id: 'w1' });
		expect(moveDestination('move:newSpace', pane)).toEqual({ type: 'new_workspace' });
		expect(moveDestination('zoom', pane)).toBeNull();
	});

	it('rename compares against the pane label, not the title', () => {
		const titled = { ...pane, title: 'zsh' };
		// The title is herdr's automatic name: typing nothing changes nothing.
		expect(paneRenameChange(titled, '')).toBeNull();
		expect(paneRenameChange(titled, 'zsh')).toEqual({ pane_id: 'w1:p2', label: 'zsh' });
		const named = { ...pane, label: 'build' };
		expect(paneRenameChange(named, ' build ')).toBeNull();
		expect(paneRenameChange(named, '')).toEqual({ pane_id: 'w1:p2', label: null });
		expect(paneRenameChange(named, 'test')).toEqual({ pane_id: 'w1:p2', label: 'test' });
	});

	it('plain shells are recognised by name', () => {
		for (const n of ['bash', 'zsh', '-zsh', '/usr/bin/fish', 'sh', 'dash', 'nu', 'pwsh', 'powershell.exe', 'CMD.EXE', 'C:\\Windows\\cmd.exe']) {
			expect(isPlainShell(n), n).toBe(true);
		}
		for (const n of ['vim', 'htop', 'mc', 'node', 'bashtop', 'zsh-helper']) {
			expect(isPlainShell(n), n).toBe(false);
		}
	});

	it('every common shell counts as plain, Windows names in any case', () => {
		const shells = ['ksh', 'mksh', 'tcsh', 'csh', 'elvish', 'xonsh', 'ash', 'dash', 'busybox', 'rbash', 'nu', 'bash', 'zsh', 'fish', 'sh', 'pwsh', 'powershell', 'cmd'];
		for (const n of shells) expect(isPlainShell(n), n).toBe(true);
		for (const n of ['NU.EXE', 'Elvish.exe', 'BusyBox.exe', 'PwSh.ExE', 'PowerShell.EXE', 'Cmd']) {
			expect(isPlainShell(n), n).toBe(true);
		}
		expect(isPlainShell('')).toBe(false);
		expect(isPlainShell('   ')).toBe(false);
	});

	it('login dashes, full paths and command lines are read as the program', () => {
		const yes = [
			'-zsh',
			'-bash',
			'/bin/bash',
			'/usr/local/bin/-fish',
			'C:\\Windows\\System32\\cmd.exe',
			'/bin/bash -l',
			'-bash --login',
			'  /bin/ksh   -i  ',
			'C:\\Program Files\\PowerShell\\7\\pwsh.exe',
			'C:\\Program Files\\PowerShell\\7\\pwsh.exe -NoLogo',
			'"C:\\Program Files\\PowerShell\\7\\pwsh.exe" -NoLogo',
			'C:\\Program Files\\Git\\bin\\bash'
		];
		for (const n of yes) expect(isPlainShell(n), n).toBe(true);
		const no = [
			'/usr/bin/vim',
			'vim /etc/zsh',
			'less /bin/bash',
			'/usr/bin/python3 -m xonsh',
			'C:\\Program Files\\Vim\\vim.exe',
			'C:\\tools\\vim.exe C:\\Windows\\System32\\cmd.exe'
		];
		for (const n of no) expect(isPlainShell(n), n).toBe(false);
	});

	it('only a non-shell foreground process takes the passthrough click', () => {
		const info = (...names: string[]) => ({
			type: 'pane_process_info',
			process_info: { pane_id: 'p', foreground_processes: names.map((name, pid) => ({ pid, name })) }
		});
		expect(foregroundTakesMouse(info('zsh'))).toBe(false);
		expect(foregroundTakesMouse(info('vim'))).toBe(true);
		expect(foregroundTakesMouse(info('bash', 'htop'))).toBe(true);
		expect(foregroundTakesMouse(info())).toBe(false);
		expect(foregroundTakesMouse(null)).toBe(false);
		expect(foregroundTakesMouse({ type: 'x' })).toBe(false);
	});

	it('Shift+F10 and the menu key open the pane menu', () => {
		const k = (key: string, mods: Partial<KeyboardEvent> = {}) => ({
			key,
			shiftKey: false,
			ctrlKey: false,
			altKey: false,
			metaKey: false,
			...mods
		});
		expect(isMenuKey(k('F10', { shiftKey: true }))).toBe(true);
		expect(isMenuKey(k('ContextMenu'))).toBe(true);
		expect(isMenuKey(k('F10'))).toBe(false);
		expect(isMenuKey(k('F10', { shiftKey: true, ctrlKey: true }))).toBe(false);
	});
});
