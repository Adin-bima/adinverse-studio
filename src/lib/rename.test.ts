import { expect, test } from 'vitest';
import { renameKey, renameParams } from './rename';

test('rename params trim', () => {
	expect(renameParams('tab', 't1', '  build  ')).toEqual({ tab_id: 't1', label: 'build' });
	expect(renameParams('workspace', 'w1', 'x')).toEqual({ workspace_id: 'w1', label: 'x' });
});
test('reset pane sends null', () => {
	expect(renameParams('pane', 'p1', '   ')).toEqual({ pane_id: 'p1', label: null });
});
test('reset tab sends tab number', () => {
	expect(renameParams('tab', 't1', '', { tabNumber: 3 })).toEqual({ tab_id: 't1', label: '3' });
});
test('reset workspace sends auto name', () => {
	expect(renameParams('workspace', 'w1', ' ', { autoName: 'repo-x' })).toEqual({
		workspace_id: 'w1',
		label: 'repo-x'
	});
});
test('rename keys', () => {
	expect(renameKey({ key: 'Enter', shiftKey: false })).toBe('commit');
	expect(renameKey({ key: 'Escape', shiftKey: false })).toBe('cancel');
	expect(renameKey({ key: 'a', shiftKey: false })).toBeNull();
});
