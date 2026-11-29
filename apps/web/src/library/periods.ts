/**
 * The periods Musify Conclude sums up: a calendar month or a calendar year, in
 * local time. Pure. Shared by Conclude itself and the home page that points to it.
 */

export type Period =
  | { level: 'year'; year: number }
  /** `month` is 1–12. */
  | { level: 'month'; year: number; month: number };

export type Level = Period['level'];

export function periodRange(period: Period): { from: number; to: number } {
  if (period.level === 'year') {
    return {
      from: new Date(period.year, 0, 1).getTime(),
      to: new Date(period.year + 1, 0, 1).getTime(),
    };
  }
  return {
    from: new Date(period.year, period.month - 1, 1).getTime(),
    to: new Date(period.year, period.month, 1).getTime(),
  };
}

export function inPeriod(at: number, period: Period): boolean {
  const { from, to } = periodRange(period);
  return at >= from && at < to;
}

export function previousPeriod(period: Period): Period {
  if (period.level === 'year') return { level: 'year', year: period.year - 1 };
  return period.month === 1
    ? { level: 'month', year: period.year - 1, month: 12 }
    : { level: 'month', year: period.year, month: period.month - 1 };
}

/** The period of the same level that holds a moment. */
export function periodOf(at: number, level: Level): Period {
  const date = new Date(at);
  return level === 'year'
    ? { level, year: date.getFullYear() }
    : { level, year: date.getFullYear(), month: date.getMonth() + 1 };
}

/** "Năm 2026", "Tháng 11, 2026". */
export function periodLabel(period: Period): string {
  return period.level === 'year' ? `Năm ${period.year}` : `Tháng ${period.month}, ${period.year}`;
}

/** How the period before is called: "tháng trước", "năm trước". */
export function previousLabel(period: Period): string {
  return period.level === 'year' ? 'năm trước' : 'tháng trước';
}

/** For a URL: "2026" or "2026-11". */
export function periodKey(period: Period): string {
  return period.level === 'year'
    ? String(period.year)
    : `${period.year}-${String(period.month).padStart(2, '0')}`;
}

export function parsePeriod(raw: string | null): Period | null {
  const match = /^(\d{4})(?:-(\d{1,2}))?$/.exec(raw?.trim() ?? '');
  if (!match) return null;
  const year = Number(match[1]);
  if (year < 2000 || year > 9999) return null;
  if (match[2] === undefined) return { level: 'year', year };
  const month = Number(match[2]);
  return month >= 1 && month <= 12 ? { level: 'month', year, month } : null;
}

export const samePeriod = (a: Period, b: Period) => periodKey(a) === periodKey(b);

/**
 * When the home page offers a Conclude: the year through December and
 * January, last month in the first week of any other month.
 */
export function concludeSeason(now: Date): Period | null {
  if (now.getMonth() === 11) return { level: 'year', year: now.getFullYear() };
  if (now.getMonth() === 0) return { level: 'year', year: now.getFullYear() - 1 };
  if (now.getDate() <= 7) return previousPeriod(periodOf(now.getTime(), 'month'));
  return null;
}
