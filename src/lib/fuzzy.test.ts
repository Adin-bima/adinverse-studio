import { expect, test } from 'vitest';
import { fuzzyScore, scoreLower } from './fuzzy';

test('fuzzy prefers word starts', () => {
  expect(fuzzyScore('fta', 'feature-a')).not.toBeNull();
  expect(fuzzyScore('tk1', 'my-task-1-notes')).not.toBeNull();
  expect(fuzzyScore('xyz', 'feature-1')).toBeNull();
  expect(fuzzyScore('fa', 'fix-as')!).toBeGreaterThan(fuzzyScore('fa', 'xfxa')!);
  expect(fuzzyScore('FA', 'fix-as')).toBe(fuzzyScore('fa', 'fix-as'));
  expect(fuzzyScore('ABC', 'a-b-c')).not.toBeNull();
  expect(fuzzyScore('', 'abc')).toBe(0);
});

test('fuzzy prefers consecutive letters', () => {
  expect(fuzzyScore('abc', 'xabcx')!).toBeGreaterThan(fuzzyScore('abc', 'xaxbxcx')!);
});

test('the best alignment wins, not the first', () => {
  // Greedy matching would take the "s" of "split" and miss the word start of "space".
  expect(fuzzyScore('sp', 'xsxx space')!).toBe(fuzzyScore('sp', 'space')!);
});

test('camelCase humps and backslash paths count as word starts', () => {
  expect(fuzzyScore('fs', 'FileSearch')!).toBeGreaterThan(fuzzyScore('fs', 'filesearch')!);
  expect(fuzzyScore('m', 'src\\mod')!).toBe(fuzzyScore('m', 'src/mod')!);
});

test('whitespace in the query is ignored; scoreLower needs lower-case input', () => {
  expect(fuzzyScore('fi le', 'file')).toBe(fuzzyScore('file', 'file'));
  expect(scoreLower('ab', 'AB', 'ab')).toBe(fuzzyScore('ab', 'AB'));
  expect(scoreLower('abc', 'ab', 'ab')).toBeNull();
});
