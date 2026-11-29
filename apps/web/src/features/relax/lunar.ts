/**
 * The Vietnamese lunisolar calendar (âm lịch), computed from the new moons and
 * the sun's longitude at UTC+7, after Hồ Ngọc Đức's well-known method. Pure.
 */

const TIME_ZONE = 7;
const DEG = Math.PI / 180;

/** Julian day number of a Gregorian date. */
export function julianDay(day: number, month: number, year: number): number {
  const a = Math.floor((14 - month) / 12);
  const y = year + 4800 - a;
  const m = month + 12 * a - 3;
  return (
    day +
    Math.floor((153 * m + 2) / 5) +
    365 * y +
    Math.floor(y / 4) -
    Math.floor(y / 100) +
    Math.floor(y / 400) -
    32045
  );
}

/** The day (local) of the k-th new moon after 1900-01-01. */
function newMoonDay(k: number): number {
  const t = k / 1236.85;
  const t2 = t * t;
  const t3 = t2 * t;
  let jd = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3;
  jd += 0.00033 * Math.sin((166.56 + 132.87 * t - 0.009173 * t2) * DEG);
  const sun = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
  const moon = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
  const latitude = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
  let c =
    (0.1734 - 0.000393 * t) * Math.sin(sun * DEG) +
    0.0021 * Math.sin(2 * DEG * sun) -
    0.4068 * Math.sin(moon * DEG) +
    0.0161 * Math.sin(DEG * 2 * moon) -
    0.0004 * Math.sin(DEG * 3 * moon) +
    0.0104 * Math.sin(DEG * 2 * latitude) -
    0.0051 * Math.sin(DEG * (sun + moon)) -
    0.0074 * Math.sin(DEG * (sun - moon)) +
    0.0004 * Math.sin(DEG * (2 * latitude + sun)) -
    0.0004 * Math.sin(DEG * (2 * latitude - sun)) -
    0.0006 * Math.sin(DEG * (2 * latitude + moon)) +
    0.001 * Math.sin(DEG * (2 * latitude - moon)) +
    0.0005 * Math.sin(DEG * (2 * moon + sun));
  const deltaT =
    t < -11
      ? 0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
      : -0.000278 + 0.000265 * t + 0.000262 * t2;
  c -= deltaT;
  return Math.floor(jd + c + 0.5 + TIME_ZONE / 24);
}

/** Which twelfth of the ecliptic the sun is in at the start of that day (0–11). */
function sunSector(dayNumber: number): number {
  const t = (dayNumber - 2451545.5 - TIME_ZONE / 24) / 36525;
  const t2 = t * t;
  const mean = 357.5291 + 35999.0503 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
  const longitude0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
  const correction =
    (1.9146 - 0.004817 * t - 0.000014 * t2) * Math.sin(DEG * mean) +
    (0.019993 - 0.000101 * t) * Math.sin(DEG * 2 * mean) +
    0.00029 * Math.sin(DEG * 3 * mean);
  let longitude = (longitude0 + correction) * DEG;
  longitude -= Math.PI * 2 * Math.floor(longitude / (Math.PI * 2));
  return Math.floor((longitude / Math.PI) * 6);
}

/** First day of the eleventh lunar month (the one holding the winter solstice) of a year. */
function month11(year: number): number {
  const k = Math.floor((julianDay(31, 12, year) - 2415021) / 29.530588853);
  const start = newMoonDay(k);
  return sunSector(start) >= 9 ? newMoonDay(k - 1) : start;
}

/** In a year of 13 months, which month after month 11 repeats (the leap month). */
function leapOffset(start11: number): number {
  const k = Math.floor((start11 - 2415021.076998695) / 29.530588853 + 0.5);
  let last;
  let index = 1;
  let sector = sunSector(newMoonDay(k + index));
  do {
    last = sector;
    index += 1;
    sector = sunSector(newMoonDay(k + index));
  } while (sector !== last && index < 14);
  return index - 1;
}

export interface LunarDate {
  day: number;
  month: number;
  year: number;
  /** A repeated (nhuận) month. */
  leap: boolean;
}

export function toLunar(day: number, month: number, year: number): LunarDate {
  const dayNumber = julianDay(day, month, year);
  const k = Math.floor((dayNumber - 2415021.076998695) / 29.530588853);
  let monthStart = newMoonDay(k + 1);
  if (monthStart > dayNumber) monthStart = newMoonDay(k);
  let a11 = month11(year);
  let b11 = a11;
  let lunarYear: number;
  if (a11 >= monthStart) {
    lunarYear = year;
    a11 = month11(year - 1);
  } else {
    lunarYear = year + 1;
    b11 = month11(year + 1);
  }
  const lunarDay = dayNumber - monthStart + 1;
  const diff = Math.floor((monthStart - a11) / 29);
  let leap = false;
  let lunarMonth = diff + 11;
  if (b11 - a11 > 365) {
    const leapDiff = leapOffset(a11);
    if (diff >= leapDiff) {
      lunarMonth = diff + 10;
      leap = diff === leapDiff;
    }
  }
  if (lunarMonth > 12) lunarMonth -= 12;
  if (lunarMonth >= 11 && diff < 4) lunarYear -= 1;
  return { day: lunarDay, month: lunarMonth, year: lunarYear, leap };
}

export function lunarOf(date: Date): LunarDate {
  return toLunar(date.getDate(), date.getMonth() + 1, date.getFullYear());
}

const STEMS = ['Giáp', 'Ất', 'Bính', 'Đinh', 'Mậu', 'Kỷ', 'Canh', 'Tân', 'Nhâm', 'Quý'];
const BRANCHES = [
  'Tý',
  'Sửu',
  'Dần',
  'Mão',
  'Thìn',
  'Tỵ',
  'Ngọ',
  'Mùi',
  'Thân',
  'Dậu',
  'Tuất',
  'Hợi',
];

/** "Bính Ngọ" for 2026. */
export function yearName(lunarYear: number): string {
  return `${STEMS[(lunarYear + 6) % 10] ?? ''} ${BRANCHES[(lunarYear + 8) % 12] ?? ''}`;
}

/** "9/10" or "1/2 nhuận": short enough for a calendar cell. */
export function shortLunar(date: LunarDate): string {
  return `${date.day}/${date.month}${date.leap ? ' nhuận' : ''}`;
}
