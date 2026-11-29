import { describe, expect, it } from 'vitest';
import {
  concludeSeason,
  inPeriod,
  parsePeriod,
  periodKey,
  periodLabel,
  periodRange,
  previousPeriod,
} from './periods';

describe('Conclude periods', () => {
  it('spans a local month or year', () => {
    const november = { level: 'month', year: 2026, month: 11 } as const;
    expect(periodRange(november)).toEqual({
      from: new Date(2026, 10, 1).getTime(),
      to: new Date(2026, 11, 1).getTime(),
    });
    expect(inPeriod(new Date(2026, 10, 30, 23, 59).getTime(), november)).toBe(true);
    expect(inPeriod(new Date(2026, 11, 1).getTime(), november)).toBe(false);
  });

  it('steps back across a year end', () => {
    expect(previousPeriod({ level: 'month', year: 2026, month: 1 })).toEqual({
      level: 'month',
      year: 2025,
      month: 12,
    });
    expect(previousPeriod({ level: 'year', year: 2026 })).toEqual({ level: 'year', year: 2025 });
  });

  it('reads and writes the URL form', () => {
    expect(parsePeriod('2026-11')).toEqual({ level: 'month', year: 2026, month: 11 });
    expect(parsePeriod('2026')).toEqual({ level: 'year', year: 2026 });
    expect(parsePeriod('2026-13')).toBeNull();
    expect(parsePeriod('all')).toBeNull();
    expect(periodKey({ level: 'month', year: 2026, month: 3 })).toBe('2026-03');
    expect(periodLabel({ level: 'month', year: 2026, month: 3 })).toBe('Tháng 3, 2026');
  });

  it('is in season for the year in December and January, else last month in the first week', () => {
    expect(concludeSeason(new Date(2026, 11, 3))).toEqual({ level: 'year', year: 2026 });
    expect(concludeSeason(new Date(2027, 0, 20))).toEqual({ level: 'year', year: 2026 });
    expect(concludeSeason(new Date(2026, 10, 5))).toEqual({
      level: 'month',
      year: 2026,
      month: 10,
    });
    expect(concludeSeason(new Date(2026, 10, 28))).toBeNull();
  });
});
