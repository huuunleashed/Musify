import { describe, expect, it } from 'vitest';
import { foldText, formatClock, formatDuration, matchesText } from './format';

describe('formatDuration', () => {
  it('formats minutes and seconds', () => {
    expect(formatDuration(5)).toBe('0:05');
    expect(formatDuration(180)).toBe('3:00');
    expect(formatDuration(257.9)).toBe('4:17');
  });

  it('adds hours when needed', () => {
    expect(formatDuration(3600)).toBe('1:00:00');
    expect(formatDuration(3725)).toBe('1:02:05');
  });

  it('is empty for missing or invalid lengths', () => {
    expect(formatDuration(null)).toBe('');
    expect(formatDuration(undefined)).toBe('');
    expect(formatDuration(0)).toBe('');
    expect(formatDuration(-4)).toBe('');
    expect(formatDuration(Number.NaN)).toBe('');
  });
});

describe('formatClock', () => {
  it('shows zero instead of nothing', () => {
    expect(formatClock(0)).toBe('0:00');
    expect(formatClock(61)).toBe('1:01');
  });
});

describe('text matching', () => {
  it('folds Vietnamese diacritics and case', () => {
    expect(foldText('Sơn Tùng M-TP')).toBe('son tung m-tp');
    expect(foldText('Đừng Làm Trái Tim Anh Đau')).toBe('dung lam trai tim anh dau');
  });

  it('matches without marks, and treats a blank needle as a match', () => {
    expect(matchesText('Như Một Người Rưng Osad', 'nguoi rung')).toBe(true);
    expect(matchesText('Như Một Người Rưng Osad', 'OSAD ')).toBe(true);
    expect(matchesText('Như Một Người Rưng', 'mưa')).toBe(false);
    expect(matchesText('anything', '   ')).toBe(true);
  });
});
