import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  buildReport,
  changeFrom,
  dayKey,
  dayPartOf,
  fromServerReport,
  longestSession,
  longestStreak,
  periodsWithPlays,
  personaFor,
  type Play,
} from './report';

const YEAR_2026 = { level: 'year', year: 2026 } as const;
const JANUARY_2026 = { level: 'month', year: 2026, month: 1 } as const;

const track = (id: string, artist: string, duration: number | null = 200): Track => ({
  id,
  title: `Bài ${id}`,
  artist,
  thumbnail: `https://i.ytimg.com/vi/${id}/hqdefault.jpg`,
  duration,
});

/** Local time, so the tests hold in any time zone. */
const at = (year: number, month: number, day: number, hour = 12) =>
  new Date(year, month - 1, day, hour).getTime();

const play = (t: Track, when: number): Play => ({ track: t, at: when });

describe('time', () => {
  it('splits the day the way the old app did', () => {
    expect([4, 5, 10, 11, 16, 17, 21, 22, 0].map(dayPartOf)).toEqual([
      'night',
      'morning',
      'morning',
      'afternoon',
      'afternoon',
      'evening',
      'evening',
      'night',
      'night',
    ]);
  });

  it('keys a play by the local day it was heard on', () => {
    expect(dayKey(at(2026, 3, 9, 1))).toBe('2026-03-09');
  });

  it('counts the longest run of days, across a month end, ignoring repeats', () => {
    expect(
      longestStreak(['2026-01-30', '2026-01-31', '2026-02-01', '2026-02-01', '2026-02-03']),
    ).toBe(3);
    expect(longestStreak([])).toBe(0);
  });
});

describe('buildReport', () => {
  const den = track('aaaaaaaaaaa', 'Đen, JustaTee');
  const min = track('bbbbbbbbbbb', 'MIN', 180);
  const odd = track('ccccccccccc', 'Đen', null);
  const plays = [
    play(den, at(2025, 12, 31, 23)),
    play(den, at(2026, 1, 1, 23)),
    play(den, at(2026, 1, 2, 9)),
    play(min, at(2026, 1, 2, 18)),
    play(odd, at(2026, 1, 4, 14)),
  ];

  it('keeps to the year or month asked for', () => {
    const report = buildReport(plays, YEAR_2026);
    expect(report.plays).toBe(4);
    expect(report.seconds).toBe(200 * 2 + 180);
    expect(report.tracks).toBe(3);
    expect(report.activeDays).toBe(3);
    expect(report.longestStreak).toBe(2);
    expect(report.firstPlayAt).toBe(at(2026, 1, 1, 23));
    expect(buildReport(plays, JANUARY_2026).plays).toBe(4);
    expect(buildReport(plays, { level: 'month', year: 2025, month: 12 }).plays).toBe(1);
  });

  it('compares with the period before and counts what was new', () => {
    const report = buildReport(plays, JANUARY_2026);
    expect(report.previous).toEqual({ plays: 1, seconds: 200 });
    // Đen's track was heard in December; MIN's and the other are new, and so is MIN.
    expect(report.discoveries).toEqual({ tracks: 2, artists: 1 });
    expect(report.opener?.at).toBe(at(2026, 1, 1, 23));
    expect(report.closer?.at).toBe(at(2026, 1, 4, 14));
    expect(changeFrom(150, 100)).toBe(50);
    expect(changeFrom(150, 0)).toBeNull();
    expect(buildReport(plays, { level: 'month', year: 2025, month: 12 }).previous).toBeNull();
  });

  it('finds the longest session and a track on repeat', () => {
    const night = [0, 4, 8, 30, 200].map((minute) =>
      play(min, at(2026, 2, 1, 20) + minute * 60_000),
    );
    expect(longestSession(night)).toEqual({
      start: at(2026, 2, 1, 20),
      seconds: 180 * 4,
      plays: 4,
    });
    const report = buildReport(night, { level: 'month', year: 2026, month: 2 });
    expect(report.onRepeat).toMatchObject({ plays: 5, date: '2026-02-01' });
    expect(buildReport(plays, JANUARY_2026).onRepeat).toBeNull();
  });

  it('ranks tracks by plays and gives each credited artist the play', () => {
    const report = buildReport(plays, YEAR_2026);
    expect(report.topTracks.map((rank) => [rank.track.id, rank.plays])).toEqual([
      ['aaaaaaaaaaa', 2],
      ['bbbbbbbbbbb', 1],
      ['ccccccccccc', 1],
    ]);
    expect(report.topArtists.map((artist) => [artist.name, artist.plays])).toEqual([
      ['Đen', 3],
      ['JustaTee', 2],
      ['MIN', 1],
    ]);
    expect(report.topArtists[0]?.topTrack).toBe('Bài aaaaaaaaaaa');
    expect(report.artists).toBe(3);
  });

  it('finds when the listening happens', () => {
    const report = buildReport(plays, YEAR_2026);
    expect(report.hours[23]).toBe(1);
    expect(report.timeline[0]).toBe(4);
    expect(report.timeline).toHaveLength(12);
    expect(buildReport(plays, JANUARY_2026).timeline).toHaveLength(31);
    expect(buildReport(plays, JANUARY_2026).timeline[1]).toBe(2);
    // 1 Jan 2026 is a Thursday, 2 Jan a Friday, 4 Jan a Sunday.
    expect(report.weekdays).toEqual([0, 0, 0, 1, 2, 0, 1]);
    expect(report.peakMonth).toEqual({ month: 1, plays: 4 });
    expect(report.peakDay).toEqual({ date: '2026-01-02', plays: 2 });
    expect(report.dayParts.map((part) => part.plays)).toEqual([1, 1, 1, 1]);
    expect(report.dayParts.every((part) => part.share === 25)).toBe(true);
  });

  it('is empty, not broken, without plays', () => {
    const report = buildReport([], YEAR_2026);
    expect(report.plays).toBe(0);
    expect(report.peakDay).toBeNull();
    expect(report.peakMonth).toBeNull();
    expect(report.peakPart).toBeNull();
    expect(report.topTracks).toEqual([]);
  });

  it('lists the periods that have plays, newest first', () => {
    expect(periodsWithPlays(plays, 'year')).toEqual([
      { level: 'year', year: 2026 },
      { level: 'year', year: 2025 },
    ]);
    expect(periodsWithPlays(plays, 'month').map((period) => period.year)).toEqual([2026, 2025]);
  });
});

describe('personaFor', () => {
  const parts = (night: number, morning = 0, evening = 0) =>
    (
      [
        ['morning', morning],
        ['afternoon', 100 - night - morning - evening],
        ['evening', evening],
        ['night', night],
      ] as const
    ).map(([id, share]) => ({ id, label: id, range: '', plays: share, share }));

  it('calls a night listener a dreamer before anything else', () => {
    expect(
      personaFor({ plays: 100, tracks: 90, artists: 40, topTrackPlays: 30, dayParts: parts(40) })
        .id,
    ).toBe('midnight-dreamer');
  });

  it('calls someone who replays one song a devotee', () => {
    expect(
      personaFor({ plays: 100, tracks: 20, artists: 5, topTrackPlays: 20, dayParts: parts(10) }).id,
    ).toBe('replay-devotee');
  });

  it('keeps every trait in range', () => {
    const persona = personaFor({
      plays: 1000,
      tracks: 1000,
      artists: 500,
      topTrackPlays: 1,
      dayParts: parts(0),
    });
    expect(persona.id).toBe('sonic-explorer');
    for (const trait of persona.traits) {
      expect(trait.value).toBeGreaterThanOrEqual(0);
      expect(trait.value).toBeLessThanOrEqual(99);
    }
  });
});

describe('fromServerReport', () => {
  it('reads the server report and names what it cannot', () => {
    const report = fromServerReport({
      year: 2026,
      overview: {
        totalPlays: 4,
        totalSeconds: 840,
        distinctSongs: 2,
        distinctArtists: 1,
        activeDays: 2,
        longestStreakDays: 2,
        firstListenAt: '2026-01-01T03:00:00.000Z',
        peakDay: { date: '2026-01-02', plays: 3 },
        peakMonth: { month: 1, plays: 4 },
      },
      topTracks: [
        {
          id: 'aaaaaaaaaaa',
          title: 'aaaaaaaaaaa',
          artist: 'Không rõ nghệ sĩ',
          count: 3,
          totalMinutes: 11,
        },
        { id: 'bbbbbbbbbbb', title: 'Payphone', artist: 'Maroon 5', count: 1, totalMinutes: 4 },
      ],
      topArtists: [{ name: 'Maroon 5', count: 1, totalMinutes: 4, topTrackTitle: 'Payphone' }],
      hourCounts: [0, 1, 0, 0, 0, 0, 0, 0, 0, 3],
      monthCounts: [4],
    });
    expect(report?.period).toEqual({ level: 'year', year: 2026 });
    expect(report?.weekdays).toBeNull();
    expect(report?.topTracks[0]?.track.title).toBe('Bài hát chưa rõ tên');
    expect(report?.topTracks[1]?.seconds).toBe(240);
    expect(report?.hours).toHaveLength(24);
    expect(report?.timeline).toEqual([4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    expect(report?.dayParts.find((part) => part.id === 'morning')?.plays).toBe(3);
    expect(report?.peakMonth).toEqual({ month: 1, plays: 4 });
    expect(report?.firstPlayAt).toBe(Date.parse('2026-01-01T03:00:00.000Z'));
  });

  it('refuses what is not a report', () => {
    expect(fromServerReport(null)).toBeNull();
    expect(fromServerReport({ year: 2026 })).toBeNull();
    expect(fromServerReport({ year: 'all', overview: {} })).toBeNull();
  });
});
