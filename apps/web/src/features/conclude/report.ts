/**
 * Musify Conclude: a month or a year of listening, in numbers. Pure.
 *
 * Built from timed plays: the device's play log (`library/playLog.ts`), or the
 * server's record of a signed-in listener's plays, which covers every device.
 * An admin's preview of someone else's year is read from the server's own
 * summary into the same shape (`fromServerReport`); what that summary does not
 * carry is null there. Days and hours are local time: a play at 1 a.m. belongs
 * to the night it was heard in, not to the UTC day before.
 */

import type { Track } from '@/lib/api';
import {
  inPeriod,
  periodOf,
  periodRange,
  previousPeriod,
  type Level,
  type Period,
} from '@/library/periods';
import { artistKey, creditedArtists, Spellings } from '@/library/stats';

export interface Play {
  track: Track;
  /** Milliseconds since the epoch. */
  at: number;
}

export type DayPartId = 'morning' | 'afternoon' | 'evening' | 'night';

export interface DayPart {
  id: DayPartId;
  label: string;
  range: string;
  plays: number;
  /** Whole percent of the period's plays. */
  share: number;
}

export interface TrackRank {
  track: Track;
  plays: number;
  seconds: number;
}

export interface ArtistRank {
  name: string;
  plays: number;
  seconds: number;
  /** The picture of their most played track; there are no artist photos in a play. */
  thumbnail: string | null;
  topTrack: string | null;
}

export interface Trait {
  label: string;
  /** 0–99. */
  value: number;
}

export interface Persona {
  id: string;
  name: string;
  subtitle: string;
  description: string;
  /** Two colours the persona's art is drawn in. */
  colors: readonly [string, string];
  traits: Trait[];
}

/** A stretch of plays with no long pause between them. */
export interface Session {
  start: number;
  seconds: number;
  plays: number;
}

/** One track played again and again on one day. */
export interface Repeat {
  track: Track;
  plays: number;
  /** `YYYY-MM-DD`. */
  date: string;
}

/** What came before the period: which tracks and artists (by key) were already heard. */
export interface Earlier {
  tracks: ReadonlySet<string>;
  artists: ReadonlySet<string>;
}

export interface ConcludeReport {
  period: Period;
  plays: number;
  /** Plays multiplied by track length; tracks of unknown length add nothing. */
  seconds: number;
  tracks: number;
  artists: number;
  activeDays: number;
  longestStreak: number;
  firstPlayAt: number | null;
  topTracks: TrackRank[];
  topArtists: ArtistRank[];
  /** Plays per hour of the day, 0–23. */
  hours: number[];
  /** Plays per month of the year (January first), or per day of the month. */
  timeline: number[];
  /** Plays per weekday, Monday first. */
  weekdays: number[] | null;
  dayParts: DayPart[];
  peakPart: DayPart | null;
  /** The busiest day, as `YYYY-MM-DD`. */
  peakDay: { date: string; plays: number } | null;
  /** 1–12; a year only. */
  peakMonth: { month: number; plays: number } | null;
  /** Tracks and artists heard for the first time in this period. */
  discoveries: { tracks: number; artists: number } | null;
  /** The period before, to compare with; null when it had no plays. */
  previous: { plays: number; seconds: number } | null;
  /** The first and the last play of the period. */
  opener: Play | null;
  closer: Play | null;
  longestSession: Session | null;
  onRepeat: Repeat | null;
  persona: Persona;
}

export const TOP_COUNT = 5;
/** Below this many plays a persona says more about chance than about the listener. */
export const PERSONA_MIN_PLAYS = 10;
/** A pause longer than this between one track ending and the next starting ends a session. */
export const SESSION_GAP_MS = 20 * 60 * 1000;
/** Fewer plays of one track in a day than this is not "on repeat". */
export const REPEAT_MIN_PLAYS = 3;
/** Plays of unknown length count as this long when telling sessions apart. */
const ASSUMED_SECONDS = 180;

const DAY_PARTS: readonly { id: DayPartId; label: string; range: string }[] = [
  { id: 'morning', label: 'Buổi sáng', range: '5h – 11h' },
  { id: 'afternoon', label: 'Buổi chiều', range: '11h – 17h' },
  { id: 'evening', label: 'Buổi tối', range: '17h – 22h' },
  { id: 'night', label: 'Đêm khuya', range: '22h – 5h' },
];

export function dayPartOf(hour: number): DayPartId {
  if (hour >= 5 && hour < 11) return 'morning';
  if (hour >= 11 && hour < 17) return 'afternoon';
  if (hour >= 17 && hour < 22) return 'evening';
  return 'night';
}

const pad = (value: number) => String(value).padStart(2, '0');

/** The local calendar day of a moment, as `YYYY-MM-DD`. */
export function dayKey(at: number): string {
  const date = new Date(at);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function dayNumber(key: string): number {
  const [year = 0, month = 1, day = 1] = key.split('-').map(Number);
  return Math.round(Date.UTC(year, month - 1, day) / 86_400_000);
}

/** The most days in a row with at least one play. */
export function longestStreak(days: Iterable<string>): number {
  const numbers = [...new Set(days)].map(dayNumber).sort((a, b) => a - b);
  let best = 0;
  let run = 0;
  let previous = Number.NaN;
  for (const day of numbers) {
    run = day === previous + 1 ? run + 1 : 1;
    best = Math.max(best, run);
    previous = day;
  }
  return best;
}

/** Days in a period's month; twelve months for a year. */
export function timelineLength(period: Period): number {
  return period.level === 'year' ? 12 : new Date(period.year, period.month, 0).getDate();
}

const clamp = (value: number, low: number, high: number) =>
  Math.min(high, Math.max(low, Math.round(value)));

/**
 * Who the listening says you are. Thresholds and words are the old app's;
 * the first rule that fits wins, in this order.
 */
export function personaFor({
  plays,
  tracks,
  artists,
  topTrackPlays,
  dayParts,
}: {
  plays: number;
  tracks: number;
  artists: number;
  topTrackPlays: number;
  dayParts: readonly DayPart[];
}): Persona {
  const share = (id: DayPartId) => dayParts.find((part) => part.id === id)?.share ?? 0;
  const night = share('night');
  const morning = share('morning');
  const evening = share('evening');
  const discovery = plays > 0 ? tracks / plays : 0.5;
  const loyalty = plays > 0 ? topTrackPlays / plays : 0.1;
  const loyaltyScore = clamp(loyalty * 260 + 20, 18, 99);
  const discoveryScore = clamp(discovery * 115 + 12, 18, 99);
  const vibeScore = clamp(Math.max(night, evening, morning) * 1.15 + 18, 20, 99);

  if (night >= 34) {
    return {
      id: 'midnight-dreamer',
      name: 'Kẻ Mộng Mơ Đêm Khuya',
      subtitle: 'Giai điệu lên ngôi khi thành phố chìm vào tĩnh lặng',
      description:
        'Bạn tìm thấy sự đồng cảm sâu sắc nhất trong những bản nhạc lúc đêm muộn, khi mọi âm thanh đều trở nên trong trẻo và chạm tới cảm xúc.',
      colors: ['#818cf8', '#f472b6'],
      traits: [
        { label: 'Nhịp đêm khuya', value: clamp(night + 32, 45, 99) },
        { label: 'Độ trung thành', value: loyaltyScore },
        { label: 'Độ khám phá', value: discoveryScore },
      ],
    };
  }
  if (loyalty >= 0.14 || topTrackPlays >= 18) {
    return {
      id: 'replay-devotee',
      name: 'Tín Đồ Replay',
      subtitle: 'Khi đã chạm đúng tần số, một bài hát là cả thế giới',
      description:
        'Bạn không chạy theo số lượng mà gắn bó sâu đậm với những giai điệu thực sự khiến tim mình rung động — nghe đi nghe lại vẫn nguyên vẹn cảm xúc.',
      colors: ['#fb7185', '#f59e0b'],
      traits: [
        { label: 'Độ trung thành', value: Math.max(76, loyaltyScore) },
        { label: 'Độ khám phá', value: discoveryScore },
        { label: 'Độ cháy giai điệu', value: vibeScore },
      ],
    };
  }
  if (discovery >= 0.62 || artists >= 28) {
    return {
      id: 'sonic-explorer',
      name: 'Nhà Thám Hiểm Giai Điệu',
      subtitle: 'Luôn mở rộng chân trời với hàng loạt sắc màu âm nhạc mới',
      description:
        'Danh sách nghe của bạn là một tấm bản đồ đa sắc — từ nghệ sĩ quen thuộc đến những khám phá bất ngờ không trùng lặp.',
      colors: ['#2dd4bf', '#38bdf8'],
      traits: [
        { label: 'Độ khám phá', value: Math.max(78, discoveryScore) },
        { label: 'Đa dạng nghệ sĩ', value: clamp(artists * 2, 55, 99) },
        { label: 'Độ trung thành', value: loyaltyScore },
      ],
    };
  }
  if (morning >= 34) {
    return {
      id: 'dawn-alchemist',
      name: 'Người Đánh Thức Bình Minh',
      subtitle: 'Nạp năng lượng mỗi sớm mai bằng những giai điệu tươi mới',
      description:
        'Âm nhạc là tách cà phê đầu ngày của bạn — khởi động nhịp sống rạng rỡ và giữ tinh thần hứng khởi suốt buổi sáng.',
      colors: ['#f59e0b', '#fb923c'],
      traits: [
        { label: 'Năng lượng sáng', value: clamp(morning + 34, 58, 99) },
        { label: 'Độ khám phá', value: discoveryScore },
        { label: 'Độ trung thành', value: loyaltyScore },
      ],
    };
  }
  if (evening >= 34) {
    return {
      id: 'twilight-curator',
      name: 'Người Giữ Nhịp Hoàng Hôn',
      subtitle: 'Thả trôi mệt mỏi sau ngày dài trong không gian âm nhạc riêng',
      description:
        'Khung giờ chiều muộn và tối là khoảng lặng vàng để bạn cân bằng lại năng lượng với những giai điệu tinh tế nhất.',
      colors: ['#c084fc', '#fb7185'],
      traits: [
        { label: 'Cảm xúc hoàng hôn', value: clamp(evening + 32, 58, 99) },
        { label: 'Độ trung thành', value: loyaltyScore },
        { label: 'Độ khám phá', value: discoveryScore },
      ],
    };
  }
  return {
    id: 'harmonic-soul',
    name: 'Tâm Hồn Đồng Điệu',
    subtitle: 'Nhịp nghe hài hòa giữa khám phá mới mẻ và những bài tủ thân quen',
    description:
      'Bạn biết cách thưởng thức âm nhạc một cách cân bằng suốt cả ngày — luôn có một giai điệu vừa vặn cho từng khoảnh khắc.',
    colors: ['#38bdf8', '#a78bfa'],
    traits: [
      { label: 'Độ cân bằng', value: 92 },
      { label: 'Độ khám phá', value: discoveryScore },
      { label: 'Độ trung thành', value: loyaltyScore },
    ],
  };
}

function shares(counts: Record<DayPartId, number>, total: number): DayPart[] {
  return DAY_PARTS.map((part) => ({
    ...part,
    plays: counts[part.id],
    share: total > 0 ? Math.round((counts[part.id] / total) * 100) : 0,
  }));
}

function busiest(parts: readonly DayPart[]): DayPart | null {
  let best: DayPart | null = null;
  for (const part of parts) if (part.plays > 0 && (!best || part.plays > best.plays)) best = part;
  return best;
}

function peakIndex(counts: readonly number[]): number {
  let best = -1;
  counts.forEach((count, index) => {
    if (count > 0 && (best < 0 || count > (counts[best] ?? 0))) best = index;
  });
  return best;
}

interface HeardTrack {
  title: string;
  thumbnail: string | null;
  plays: number;
}

interface ArtistTally {
  spellings: Spellings;
  plays: number;
  seconds: number;
  byTrack: Map<string, HeardTrack>;
}

/** What was heard before a moment, from the plays themselves. */
export function earlierFrom(plays: readonly Play[], before: number): Earlier {
  const tracks = new Set<string>();
  const artists = new Set<string>();
  for (const { track, at } of plays) {
    if (at >= before) continue;
    tracks.add(track.id);
    for (const name of creditedArtists(track.artist)) artists.add(artistKey(name));
  }
  return { tracks, artists };
}

/** The longest run of plays without a long pause, in time order. */
export function longestSession(sorted: readonly Play[]): Session | null {
  let best: Session | null = null;
  let current: Session | null = null;
  let endsAt = 0;
  for (const { track, at } of sorted) {
    const length = track.duration ?? 0;
    if (current && at - endsAt <= SESSION_GAP_MS) {
      current.seconds += length;
      current.plays += 1;
    } else {
      current = { start: at, seconds: length, plays: 1 };
    }
    endsAt = Math.max(endsAt, at + (track.duration ?? ASSUMED_SECONDS) * 1000);
    if (!best || current.seconds > best.seconds) best = { ...current };
  }
  return best && best.plays > 1 ? best : null;
}

/**
 * The period's numbers. `plays` may hold more than the period (the device's
 * whole log): what came before tells discoveries and the period before apart.
 * Pass `earlier` when the plays given do not reach back to the beginning.
 */
export function buildReport(
  plays: readonly Play[],
  period: Period,
  earlier?: Earlier,
): ConcludeReport {
  const { from } = periodRange(period);
  const chosen = plays.filter((play) => inPeriod(play.at, period)).sort((a, b) => a.at - b.at);
  const before = earlier ?? earlierFrom(plays, from);
  const last = previousPeriod(period);
  const previousPlays = plays.filter((play) => inPeriod(play.at, last));

  const byTrack = new Map<string, TrackRank & { last: number }>();
  const byArtist = new Map<string, ArtistTally>();
  const byDay = new Map<string, number>();
  const byDayTrack = new Map<string, Repeat>();
  const hours = Array.from({ length: 24 }, () => 0);
  const timeline = Array.from({ length: timelineLength(period) }, () => 0);
  const weekdays = Array.from({ length: 7 }, () => 0);
  const parts: Record<DayPartId, number> = { morning: 0, afternoon: 0, evening: 0, night: 0 };
  const newTracks = new Set<string>();
  const newArtists = new Set<string>();
  let seconds = 0;

  for (const { track, at } of chosen) {
    const length = track.duration ?? 0;
    seconds += length;
    const date = new Date(at);
    hours[date.getHours()] = (hours[date.getHours()] ?? 0) + 1;
    const slot = period.level === 'year' ? date.getMonth() : date.getDate() - 1;
    timeline[slot] = (timeline[slot] ?? 0) + 1;
    const weekday = (date.getDay() + 6) % 7;
    weekdays[weekday] = (weekdays[weekday] ?? 0) + 1;
    parts[dayPartOf(date.getHours())] += 1;
    const day = dayKey(at);
    byDay.set(day, (byDay.get(day) ?? 0) + 1);
    if (!before.tracks.has(track.id)) newTracks.add(track.id);

    const repeat = byDayTrack.get(`${day}|${track.id}`);
    if (repeat) {
      repeat.plays += 1;
      repeat.track = track;
    } else {
      byDayTrack.set(`${day}|${track.id}`, { track, plays: 1, date: day });
    }

    const known = byTrack.get(track.id);
    if (known) {
      known.plays += 1;
      known.seconds += length;
      // The latest name and picture win: titles get corrected, artwork improves.
      if (at >= known.last) {
        known.track = track;
        known.last = at;
      }
    } else {
      byTrack.set(track.id, { track, plays: 1, seconds: length, last: at });
    }

    for (const name of creditedArtists(track.artist)) {
      const key = artistKey(name);
      if (!before.artists.has(key)) newArtists.add(key);
      const tally = byArtist.get(key) ?? {
        spellings: new Spellings(),
        plays: 0,
        seconds: 0,
        byTrack: new Map<string, HeardTrack>(),
      };
      tally.plays += 1;
      tally.seconds += length;
      tally.spellings.add(name, 1);
      const heard = tally.byTrack.get(track.id) ?? {
        title: track.title,
        thumbnail: track.thumbnail,
        plays: 0,
      };
      heard.plays += 1;
      tally.byTrack.set(track.id, heard);
      byArtist.set(key, tally);
    }
  }

  const topTracks = [...byTrack.values()]
    .sort(
      (a, b) =>
        b.plays - a.plays ||
        b.seconds - a.seconds ||
        a.track.title.localeCompare(b.track.title, 'vi'),
    )
    .slice(0, TOP_COUNT)
    .map(({ track, plays: count, seconds: heard }) => ({ track, plays: count, seconds: heard }));

  const topArtists = [...byArtist.values()]
    .map((tally) => ({ ...tally, name: tally.spellings.best }))
    .sort(
      (a, b) => b.plays - a.plays || b.seconds - a.seconds || a.name.localeCompare(b.name, 'vi'),
    )
    .slice(0, TOP_COUNT)
    .map((tally) => {
      const favourite = [...tally.byTrack.values()].sort((a, b) => b.plays - a.plays)[0];
      return {
        name: tally.name,
        plays: tally.plays,
        seconds: tally.seconds,
        thumbnail: favourite?.thumbnail ?? null,
        topTrack: favourite?.title ?? null,
      };
    });

  let peakDay: ConcludeReport['peakDay'] = null;
  for (const [date, count] of byDay) {
    if (!peakDay || count > peakDay.plays || (count === peakDay.plays && date < peakDay.date)) {
      peakDay = { date, plays: count };
    }
  }
  let onRepeat: Repeat | null = null;
  for (const repeat of byDayTrack.values()) {
    if (repeat.plays >= REPEAT_MIN_PLAYS && (!onRepeat || repeat.plays > onRepeat.plays)) {
      onRepeat = repeat;
    }
  }
  const month = period.level === 'year' ? peakIndex(timeline) : -1;
  const dayParts = shares(parts, chosen.length);

  return {
    period,
    plays: chosen.length,
    seconds,
    tracks: byTrack.size,
    artists: byArtist.size,
    activeDays: byDay.size,
    longestStreak: longestStreak(byDay.keys()),
    firstPlayAt: chosen[0]?.at ?? null,
    topTracks,
    topArtists,
    hours,
    timeline,
    weekdays,
    dayParts,
    peakPart: busiest(dayParts),
    peakDay,
    peakMonth: month >= 0 ? { month: month + 1, plays: timeline[month] ?? 0 } : null,
    discoveries: { tracks: newTracks.size, artists: newArtists.size },
    previous:
      previousPlays.length > 0
        ? {
            plays: previousPlays.length,
            seconds: previousPlays.reduce((sum, play) => sum + (play.track.duration ?? 0), 0),
          }
        : null,
    opener: chosen[0] ?? null,
    closer: chosen.length > 1 ? (chosen.at(-1) ?? null) : null,
    longestSession: longestSession(chosen),
    onRepeat,
    persona: personaFor({
      plays: chosen.length,
      tracks: byTrack.size,
      artists: byArtist.size,
      topTrackPlays: topTracks[0]?.plays ?? 0,
      dayParts,
    }),
  };
}

/** Periods of a level that have plays, newest first. */
export function periodsWithPlays(plays: readonly Play[], level: Level): Period[] {
  const seen = new Map<string, Period>();
  for (const { at } of plays) {
    const period = periodOf(at, level);
    const key = period.level === 'year' ? `${period.year}` : `${period.year}-${period.month}`;
    if (!seen.has(key)) seen.set(key, period);
  }
  return [...seen.values()].sort((a, b) => periodRange(b).from - periodRange(a).from);
}

/** Percent change from the period before, rounded; null when there is nothing to compare. */
export function changeFrom(now: number, before: number | undefined): number | null {
  if (!before) return null;
  return Math.round(((now - before) / before) * 100);
}

// --- The server's report (admin preview) -------------------------------------

type Raw = Record<string, unknown>;

const object = (value: unknown): Raw | null =>
  typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Raw) : null;
const list = (value: unknown): unknown[] => (Array.isArray(value) ? value : []);
const number = (value: unknown): number =>
  typeof value === 'number' && Number.isFinite(value) ? value : 0;
const text = (value: unknown): string => (typeof value === 'string' ? value : '');
const counts = (value: unknown, length: number): number[] =>
  Array.from({ length }, (_, index) => Math.max(0, number(list(value)[index])));

/**
 * Reads `GET /api/admin/conclude/preview`'s `report`. Rows the server logged
 * before plays carried names have the video id as their title; they show as
 * an unnamed track. The persona is worked out here, as for the device's own.
 */
export function fromServerReport(raw: unknown): ConcludeReport | null {
  const report = object(raw);
  const overview = object(report?.overview);
  if (!report || !overview) return null;
  // The admin preview is of a year; the server's "whole journey" has no place here.
  if (typeof report.year !== 'number') return null;
  const period: Period = { level: 'year', year: report.year };

  const topTracks: TrackRank[] = list(report.topTracks).flatMap((item) => {
    const row = object(item);
    const id = text(row?.id);
    if (!row || !id) return [];
    const title = text(row.title);
    return [
      {
        track: {
          id,
          title: title && title !== id ? title : 'Bài hát chưa rõ tên',
          artist: text(row.artist) || 'Không rõ nghệ sĩ',
          thumbnail: text(row.thumbnail) || null,
          duration: number(row.duration) || null,
        },
        plays: number(row.count),
        seconds: number(row.totalMinutes) * 60,
      },
    ];
  });

  const topArtists: ArtistRank[] = list(report.topArtists).flatMap((item) => {
    const row = object(item);
    const name = text(row?.name);
    if (!row || !name) return [];
    return [
      {
        name,
        plays: number(row.count),
        seconds: number(row.totalMinutes) * 60,
        thumbnail: text(row.thumbnail) || null,
        topTrack: text(row.topTrackTitle) || null,
      },
    ];
  });

  const hours = counts(report.hourCounts, 24);
  const months = counts(report.monthCounts, 12);
  const plays = number(overview.totalPlays);
  const parts: Record<DayPartId, number> = { morning: 0, afternoon: 0, evening: 0, night: 0 };
  hours.forEach((count, hour) => {
    parts[dayPartOf(hour)] += count;
  });
  const dayParts = shares(parts, plays);
  const peakDayRaw = object(overview.peakDay);
  const peakMonthRaw = object(overview.peakMonth);
  const first = Date.parse(text(overview.firstListenAt));
  const tracks = number(overview.distinctSongs);
  const artists = number(overview.distinctArtists);

  return {
    period,
    plays,
    seconds: number(overview.totalSeconds),
    tracks,
    artists,
    activeDays: number(overview.activeDays),
    longestStreak: number(overview.longestStreakDays),
    firstPlayAt: Number.isFinite(first) ? first : null,
    topTracks,
    topArtists,
    hours,
    timeline: months,
    weekdays: null,
    dayParts,
    peakPart: busiest(dayParts),
    peakDay:
      peakDayRaw && text(peakDayRaw.date)
        ? { date: text(peakDayRaw.date), plays: number(peakDayRaw.plays) }
        : null,
    peakMonth:
      peakMonthRaw && number(peakMonthRaw.month) >= 1
        ? { month: number(peakMonthRaw.month), plays: number(peakMonthRaw.plays) }
        : null,
    discoveries: null,
    previous: null,
    opener: null,
    closer: null,
    longestSession: null,
    onRepeat: null,
    persona: personaFor({
      plays,
      tracks,
      artists,
      topTrackPlays: topTracks[0]?.plays ?? 0,
      dayParts,
    }),
  };
}
