import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  artistKey,
  countPlay,
  countsAsPlay,
  creditedArtists,
  formatListening,
  mostPlayed,
  sanitizeStats,
  STATS_LIMIT,
  summarize,
  topArtists,
  topTracks,
  wrapUpSeason,
  type PlayStat,
} from './stats';

const track = (id: string, artist = 'A', duration: number | null = 200): Track => ({
  id,
  title: `T ${id}`,
  artist,
  thumbnail: null,
  duration,
});

const played = (plays: [Track, number][]): PlayStat[] => {
  let stats: PlayStat[] = [];
  plays.forEach(([item, times], index) => {
    for (let n = 0; n < times; n += 1) stats = countPlay(stats, item, 1000 * (index + 1) + n);
  });
  return stats;
};

describe('countsAsPlay', () => {
  it('needs thirty seconds of a normal track', () => {
    expect(countsAsPlay(29, 200)).toBe(false);
    expect(countsAsPlay(30, 200)).toBe(true);
  });

  it('needs half of a short one', () => {
    expect(countsAsPlay(10, 40)).toBe(false);
    expect(countsAsPlay(20, 40)).toBe(true);
  });

  it('falls back to thirty seconds when the length is unknown', () => {
    expect(countsAsPlay(12, Number.NaN)).toBe(false);
    expect(countsAsPlay(31, 0)).toBe(true);
  });
});

describe('countPlay', () => {
  it('counts repeats on one entry and keeps the first play time', () => {
    const stats = countPlay(countPlay([], track('a'), 10), track('a'), 50);
    expect(stats).toHaveLength(1);
    expect(stats[0]).toMatchObject({ count: 2, firstPlayedAt: 10, lastPlayedAt: 50 });
  });

  it('puts the latest play first', () => {
    const stats = played([
      [track('a'), 1],
      [track('b'), 1],
    ]);
    expect(stats.map((stat) => stat.track.id)).toEqual(['b', 'a']);
  });

  it('stores only what a list needs', () => {
    const [stat] = countPlay([], { ...track('a'), rank: 2, durationLabel: '3:20' }, 1);
    expect(stat?.track).toEqual(track('a'));
  });

  it('forgets the tracks not heard for longest', () => {
    let stats: PlayStat[] = [];
    for (let index = 0; index < STATS_LIMIT + 5; index += 1) {
      stats = countPlay(stats, track(`t${index}`), index);
    }
    expect(stats).toHaveLength(STATS_LIMIT);
    expect(stats.at(-1)?.track.id).toBe('t5');
  });
});

describe('summarize', () => {
  it('adds up plays, time, tracks and artists', () => {
    const stats = played([
      [track('a', 'MIN, Trúc Nhân', 100), 3],
      [track('b', 'min', 50), 2],
      [track('c', 'Đen', null), 1],
    ]);
    expect(summarize(stats)).toEqual({
      plays: 6,
      seconds: 400,
      tracks: 3,
      artists: 3,
      since: 1000,
    });
  });

  it('is empty with nothing counted', () => {
    expect(summarize([])).toEqual({ plays: 0, seconds: 0, tracks: 0, artists: 0, since: null });
  });
});

describe('rankings', () => {
  const stats = played([
    [track('a', 'Đen'), 2],
    [track('b', 'Đen, JustaTee'), 5],
    [track('c', 'MIN ft. Đen'), 2],
  ]);

  it('ranks tracks by plays, the more recent first among equals', () => {
    expect(topTracks(stats, 3).map((stat) => stat.track.id)).toEqual(['b', 'c', 'a']);
    expect(topTracks(stats, 1)).toHaveLength(1);
  });

  it('credits every artist on a track', () => {
    expect(topArtists(stats, 5)).toEqual([
      { name: 'Đen', plays: 9 },
      { name: 'JustaTee', plays: 5 },
      { name: 'MIN', plays: 2 },
    ]);
  });
});

describe('creditedArtists', () => {
  it('splits the usual ways of crediting several people', () => {
    expect(creditedArtists('MIN, Trúc Nhân')).toEqual(['MIN', 'Trúc Nhân']);
    expect(creditedArtists('A ft. B & C feat D')).toEqual(['A', 'B', 'C', 'D']);
    expect(creditedArtists('Alex x Bảo')).toEqual(['Alex', 'Bảo']);
    expect(creditedArtists('')).toEqual([]);
  });
});

describe('formatListening', () => {
  it('uses the largest units that say something', () => {
    expect(formatListening(59)).toBe('0 phút');
    expect(formatListening(45 * 60)).toBe('45 phút');
    expect(formatListening(3 * 3600)).toBe('3 giờ');
    expect(formatListening(3 * 3600 + 20 * 60)).toBe('3 giờ 20 phút');
    expect(formatListening(52 * 3600)).toBe('2 ngày 4 giờ');
    expect(formatListening(48 * 3600)).toBe('2 ngày');
  });
});

describe('sanitizeStats', () => {
  it('reads back what was written', () => {
    const stats = played([[track('a'), 2]]);
    expect(sanitizeStats(JSON.parse(JSON.stringify(stats)))).toEqual(stats);
  });

  it('drops what does not describe a counted track', () => {
    expect(sanitizeStats('nope')).toEqual([]);
    expect(
      sanitizeStats([
        null,
        { track: { id: 'a' }, count: 1 },
        { track: track('b'), count: 0 },
        { track: track('c'), count: 2.7, lastPlayedAt: 9 },
      ]),
    ).toEqual([{ track: track('c'), count: 2, firstPlayedAt: 9, lastPlayedAt: 9 }]);
  });
});

describe('artistKey', () => {
  it('sets accents, the đ and case aside', () => {
    expect(artistKey('Đen')).toBe(artistKey('Den'));
    expect(artistKey('Sơn Tùng  M-TP')).toBe(artistKey('son tung m-tp'));
    expect(artistKey('MIN')).not.toBe(artistKey('Đen'));
  });

  it('shows the spelling heard most, accents winning a tie', () => {
    const den = { id: 'aaaaaaaaaaa', title: 'A', artist: 'Den', thumbnail: null, duration: 100 };
    const real = { ...den, id: 'bbbbbbbbbbb', artist: 'Đen' };
    expect(
      topArtists(
        [
          { track: den, count: 2, firstPlayedAt: 0, lastPlayedAt: 0 },
          { track: real, count: 2, firstPlayedAt: 0, lastPlayedAt: 0 },
        ],
        5,
      ),
    ).toEqual([{ name: 'Đen', plays: 4 }]);
  });
});

describe('wrapUpSeason', () => {
  it('is in season in December and January', () => {
    expect(wrapUpSeason(new Date(2026, 11, 3))).toBe(2026);
    expect(wrapUpSeason(new Date(2027, 0, 20))).toBe(2026);
    expect(wrapUpSeason(new Date(2026, 10, 28))).toBeNull();
  });
});

describe('mostPlayed', () => {
  const a = { id: 'aaaaaaaaaaa', title: 'A', artist: 'X', thumbnail: null, duration: 100 };
  const b = { id: 'bbbbbbbbbbb', title: 'B', artist: 'Y', thumbnail: null, duration: 100 };
  it('ranks by plays, then by the latest heard', () => {
    expect(
      mostPlayed(
        [
          { track: a, at: 1 },
          { track: b, at: 2 },
          { track: b, at: 3 },
          { track: a, at: 4 },
          { track: { ...b, id: 'ccccccccccc' }, at: 5 },
        ],
        2,
      ).map((track) => track.id),
    ).toEqual(['aaaaaaaaaaa', 'bbbbbbbbbbb']);
  });
});
