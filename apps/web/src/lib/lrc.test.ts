import { describe, expect, it } from 'vitest';
import { activeLineIndex, parseLrc } from './lrc';

describe('parseLrc', () => {
  it('reads stamps, skips metadata and blank lines, and sorts by time', () => {
    const lines = parseLrc(
      ['[ar:Someone]', '', '[00:14.98] Second', '[00:05.5]First', '[01:02.250] Third'].join('\n'),
    );
    expect(lines).toEqual([
      { time: 5.5, text: 'First' },
      { time: 14.98, text: 'Second' },
      { time: 62.25, text: 'Third' },
    ]);
  });

  it('repeats a line that carries several stamps', () => {
    expect(parseLrc('[00:10.00][00:40.00] Chorus')).toEqual([
      { time: 10, text: 'Chorus' },
      { time: 40, text: 'Chorus' },
    ]);
  });

  it('keeps instrumental gaps as empty lines and handles CRLF', () => {
    expect(parseLrc('[00:01.00] A\r\n[00:09.00]\r\n')).toEqual([
      { time: 1, text: 'A' },
      { time: 9, text: '' },
    ]);
  });
});

describe('activeLineIndex', () => {
  const lines = parseLrc('[00:05.00] a\n[00:10.00] b\n[00:20.00] c');

  it('is -1 before the first line', () => {
    expect(activeLineIndex(lines, 0)).toBe(-1);
    expect(activeLineIndex([], 12)).toBe(-1);
  });

  it('picks the latest line that has started', () => {
    expect(activeLineIndex(lines, 5)).toBe(0);
    expect(activeLineIndex(lines, 9.99)).toBe(0);
    expect(activeLineIndex(lines, 10)).toBe(1);
    expect(activeLineIndex(lines, 500)).toBe(2);
  });
});
