import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import { filterTracks, sortTracks } from './sorting';
import type { PlayStat } from './stats';

const track = (id: string, title: string, artist: string, duration: number): Track => ({
  id,
  title,
  artist,
  thumbnail: null,
  duration,
});

// Favourites order: newest first.
const tracks = [
  track('c', 'Đi về nhà', 'Đen', 205),
  track('b', 'anh nhà ở đâu thế', 'AMEE', 230),
  track('a', 'Bánh mì không', 'Đạt G', 180),
];
const stats = new Map<string, PlayStat>([
  ['a', { track: tracks[2] as Track, count: 9, firstPlayedAt: 1, lastPlayedAt: 300 }],
  ['b', { track: tracks[1] as Track, count: 2, firstPlayedAt: 1, lastPlayedAt: 900 }],
]);
const list = { tracks, stats, storedNewestFirst: true };
const ids = (sorted: Track[]) => sorted.map((item) => item.id).join('');

describe('sorting the library', () => {
  it('keeps the stored order for date added, either way round', () => {
    expect(ids(sortTracks(list, 'added', 'desc'))).toBe('cba');
    expect(ids(sortTracks(list, 'added', 'asc'))).toBe('abc');
    const playlist = { tracks: [...tracks].reverse(), stats, storedNewestFirst: false };
    expect(ids(sortTracks(playlist, 'added', 'desc'))).toBe('cba');
  });

  it('sorts titles the Vietnamese way, case and accents aside', () => {
    expect(ids(sortTracks(list, 'title', 'asc'))).toBe('bac');
  });

  it('sorts by plays, by when last heard, and by length', () => {
    expect(ids(sortTracks(list, 'plays', 'desc'))).toBe('abc');
    expect(ids(sortTracks(list, 'recent', 'desc'))).toBe('bac');
    expect(ids(sortTracks(list, 'length', 'asc'))).toBe('acb');
  });

  it('filters on title or artist without accents', () => {
    expect(ids(filterTracks(tracks, 'den'))).toBe('c');
    expect(ids(filterTracks(tracks, 'NHA'))).toBe('cb');
    expect(ids(filterTracks(tracks, '  '))).toBe('cba');
  });
});
