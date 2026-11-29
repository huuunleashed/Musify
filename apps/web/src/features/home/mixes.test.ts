import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import type { PlayStat } from '@/library/stats';
import {
  dailyShuffle,
  favouriteArtists,
  greeting,
  mixCards,
  onRepeat,
  throwback,
  weekStats,
} from './mixes';

const DAY = 24 * 60 * 60 * 1000;
const NOW = new Date(2026, 10, 29, 20, 0).getTime();

const track = (id: string, artist = 'Đen', duration = 200): Track => ({
  id: id.padEnd(11, 'x'),
  title: `Bài ${id}`,
  artist,
  thumbnail: null,
  duration,
});

const stat = (id: string, count: number, daysAgo: number, artist = 'Đen'): PlayStat => ({
  track: track(id, artist),
  count,
  firstPlayedAt: NOW - 90 * DAY,
  lastPlayedAt: NOW - daysAgo * DAY,
});

describe('mixes', () => {
  it('shuffles the same way within a day and differently the next', () => {
    const items = Array.from({ length: 20 }, (_, index) => index);
    expect(dailyShuffle(items, NOW)).toEqual(dailyShuffle(items, NOW + 60_000));
    expect(dailyShuffle(items, NOW)).not.toEqual(dailyShuffle(items, NOW + DAY));
    expect([...dailyShuffle(items, NOW)].sort((a, b) => a - b)).toEqual(items);
  });

  it('puts recent favourites on repeat and old ones in throwback', () => {
    const stats = [stat('a', 9, 1), stat('b', 2, 3), stat('c', 1, 1), stat('d', 6, 60)];
    expect(onRepeat(stats, NOW).map((item) => item.id[0])).toEqual(['a', 'b']);
    expect(throwback(stats, NOW).map((item) => item.id[0])).toEqual(['d']);
  });

  it('finds the most played artists with their best track as the seed', () => {
    const stats = [
      stat('a', 5, 1, 'Đen, JustaTee'),
      stat('b', 2, 1, 'MIN'),
      stat('c', 4, 2, 'MIN'),
    ];
    const artists = favouriteArtists(stats);
    expect(artists.map((artist) => artist.name)).toEqual(['MIN', 'Đen']);
    expect(artists[0]?.seed.id[0]).toBe('c');
  });

  it('offers only mixes with enough in them', () => {
    const favorites = [track('a'), track('b'), track('c')];
    expect(mixCards(favorites, [], [], NOW)).toEqual([]);
    const cards = mixCards([...favorites, track('d')], [], [track('s')], NOW);
    expect(cards.map((card) => card.id)).toEqual(['discover', 'favorites']);
  });
});

describe('week in numbers', () => {
  it('adds up the week, compares it with the one before, and counts the streak', () => {
    const plays = [
      { track: track('a', 'Đen, MIN', 300), at: NOW - 1 * 60_000 },
      { track: track('a', 'Đen, MIN', 300), at: NOW - DAY },
      { track: track('b', 'MIN', 0), at: NOW - 2 * DAY },
      { track: track('c', 'Vũ', 120), at: NOW - 9 * DAY },
    ];
    const week = weekStats(plays, NOW);
    expect(week.plays).toBe(3);
    expect(week.seconds).toBe(300 + 300 + 210);
    expect(week.change).toBeCloseTo((810 - 120) / 120);
    expect(week.topArtist).toBe('MIN');
    expect(week.topTrack?.id[0]).toBe('a');
    expect(week.streak).toBe(3);
  });

  it('keeps a streak that ended yesterday, and has none without plays', () => {
    expect(weekStats([{ track: track('a'), at: NOW - DAY }], NOW).streak).toBe(1);
    const empty = weekStats([], NOW);
    expect(empty.streak).toBe(0);
    expect(empty.change).toBeNull();
    expect(empty.topArtist).toBeNull();
  });

  it('greets by the hour', () => {
    expect(greeting(new Date(2026, 0, 1, 7))).toBe('Chào buổi sáng');
    expect(greeting(new Date(2026, 0, 1, 21))).toBe('Chào buổi tối');
    expect(greeting(new Date(2026, 0, 1, 2))).toBe('Khuya rồi');
  });
});
