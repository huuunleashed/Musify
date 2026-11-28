/**
 * Wrap-Up: a period of listening, in numbers. Pure.
 *
 * Built from the device's play log (`library/playLog.ts`); an admin's preview
 * of someone else's year is read from the server's report into the same shape
 * (`fromServerReport`). Days and hours are local time: a play at 1 a.m. belongs
 * to the night it was heard in, not to the UTC day before.
 */

import type { Track } from '@/lib/api';
import { artistKey, creditedArtists, Spellings } from '@/library/stats';

export { wrapUpSeason } from '@/library/stats';

export interface Play {
  track: Track;
  /** Milliseconds since the epoch. */
  at: number;
}

/** A calendar year, or everything. */
export type Period = number | 'all';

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

export interface WrapUpReport {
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
  /** Plays per month, January first. */
  months: number[];
  dayParts: DayPart[];
  peakPart: DayPart | null;
  /** The busiest day, as `YYYY-MM-DD`. */
  peakDay: { date: string; plays: number } | null;
  /** 1–12. */
  peakMonth: { month: number; plays: number } | null;
  persona: Persona;
}

export const TOP_COUNT = 5;
/** Below this many plays a persona says more about chance than about the listener. */
export const PERSONA_MIN_PLAYS = 10;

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

export function inPeriod(at: number, period: Period): boolean {
  return period === 'all' || new Date(at).getFullYear() === period;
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

export function buildReport(plays: readonly Play[], period: Period): WrapUpReport {
  const chosen = plays.filter((play) => inPeriod(play.at, period));
  const byTrack = new Map<string, TrackRank & { last: number }>();
  const byArtist = new Map<string, ArtistTally>();
  const byDay = new Map<string, number>();
  const hours = Array.from({ length: 24 }, () => 0);
  const months = Array.from({ length: 12 }, () => 0);
  const parts: Record<DayPartId, number> = { morning: 0, afternoon: 0, evening: 0, night: 0 };
  let seconds = 0;
  let firstPlayAt: number | null = null;

  for (const { track, at } of chosen) {
    const length = track.duration ?? 0;
    seconds += length;
    if (firstPlayAt === null || at < firstPlayAt) firstPlayAt = at;
    const date = new Date(at);
    hours[date.getHours()] = (hours[date.getHours()] ?? 0) + 1;
    months[date.getMonth()] = (months[date.getMonth()] ?? 0) + 1;
    parts[dayPartOf(date.getHours())] += 1;
    const day = dayKey(at);
    byDay.set(day, (byDay.get(day) ?? 0) + 1);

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

  let peakDay: WrapUpReport['peakDay'] = null;
  for (const [date, count] of byDay) {
    if (!peakDay || count > peakDay.plays || (count === peakDay.plays && date < peakDay.date)) {
      peakDay = { date, plays: count };
    }
  }
  const month = peakIndex(months);
  const dayParts = shares(parts, chosen.length);

  return {
    period,
    plays: chosen.length,
    seconds,
    tracks: byTrack.size,
    artists: byArtist.size,
    activeDays: byDay.size,
    longestStreak: longestStreak(byDay.keys()),
    firstPlayAt,
    topTracks,
    topArtists,
    hours,
    months,
    dayParts,
    peakPart: busiest(dayParts),
    peakDay,
    peakMonth: month >= 0 ? { month: month + 1, plays: months[month] ?? 0 } : null,
    persona: personaFor({
      plays: chosen.length,
      tracks: byTrack.size,
      artists: byArtist.size,
      topTrackPlays: topTracks[0]?.plays ?? 0,
      dayParts,
    }),
  };
}

/** Years that have plays, newest first. */
export function yearsWithPlays(plays: readonly Play[]): number[] {
  const years = new Set<number>();
  for (const play of plays) years.add(new Date(play.at).getFullYear());
  return [...years].sort((a, b) => b - a);
}

export function periodLabel(period: Period): string {
  return period === 'all' ? 'Toàn hành trình' : `Năm ${period}`;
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
 * Reads `GET /api/admin/wrap-up/preview`'s `report`. Rows the server logged
 * before plays carried names have the video id as their title; they show as
 * an unnamed track. The persona is worked out here, as for the device's own.
 */
export function fromServerReport(raw: unknown): WrapUpReport | null {
  const report = object(raw);
  const overview = object(report?.overview);
  if (!report || !overview) return null;
  const period: Period = typeof report.year === 'number' ? report.year : 'all';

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
    months,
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
    persona: personaFor({
      plays,
      tracks,
      artists,
      topTrackPlays: topTracks[0]?.plays ?? 0,
      dayParts,
    }),
  };
}
