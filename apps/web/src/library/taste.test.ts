import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import { buildTaste, describeTaste, detectGenres, splitArtists } from './taste';

const NOW = Date.UTC(2026, 10, 28);
const DAY = 24 * 60 * 60 * 1000;

const track = (id: string, title: string, artist: string): Track => ({
  id: id.padEnd(11, '_'),
  title,
  artist,
  thumbnail: null,
  duration: 200,
});

describe('detectGenres', () => {
  it('finds names that start with a Vietnamese letter', () => {
    // The old rules used ASCII-only \b and never matched "Đen".
    expect(detectGenres({ title: 'Bài Này Chill Phết', artist: 'Đen, MIN' })).toContain(
      'Rap / Hip-Hop',
    );
  });

  it('puts the specific genre before the broad one', () => {
    expect(detectGenres({ title: 'Hai Triệu Năm', artist: 'Đen, Biên' })).toEqual([
      'Rap / Hip-Hop',
      'V-Pop',
    ]);
    expect(detectGenres({ title: 'Seven', artist: 'Jungkook' })).toEqual(['K-Pop']);
  });

  it('does not match names inside other words', () => {
    // "iu" inside "Liu", "min" inside "Minh", "ive" inside "Alive".
    expect(detectGenres({ title: 'Alive', artist: 'Liu Grace' })).toEqual([]);
    expect(detectGenres({ title: 'Remember', artist: 'Minh' })).toEqual([]);
  });
});

describe('splitArtists', () => {
  it('splits a credit line and drops channel boilerplate', () => {
    expect(splitArtists('Đen ft. MIN, JustaTee')).toEqual(['Đen', 'MIN', 'JustaTee']);
    expect(splitArtists('B Ray x Masew & Amee')).toEqual(['B Ray', 'Masew', 'Amee']);
    expect(splitArtists('Sơn Tùng M-TP - Topic')).toEqual(['Sơn Tùng M-TP']);
    expect(splitArtists('Various Artists')).toEqual([]);
    // "x" and "with" only between names, never inside one.
    expect(splitArtists('Alex Withers')).toEqual(['Alex Withers']);
  });
});

describe('buildTaste', () => {
  it('has nothing to say about an empty library', () => {
    expect(buildTaste([], [], NOW)).toBeNull();
  });

  it('seeds from one track per artist first, then by strength', () => {
    const history = [
      { track: track('a1', 'Lạc Trôi', 'Sơn Tùng M-TP'), playedAt: NOW - DAY },
      { track: track('a2', 'Nơi Này Có Anh', 'Sơn Tùng M-TP'), playedAt: NOW - DAY },
      { track: track('b1', 'Đi Về Nhà', 'Đen, JustaTee'), playedAt: NOW - 20 * DAY },
    ];
    const favorites = [track('a1', 'Lạc Trôi', 'Sơn Tùng M-TP')];
    const taste = buildTaste(history, favorites, NOW);
    expect(taste?.seeds.map((id) => id.replace(/_+$/, ''))).toEqual(['a1', 'b1', 'a2']);
    expect(taste?.artists[0]).toBe('Sơn Tùng M-TP');
    expect(taste?.genres).toContain('V-Pop');
    expect(taste?.exclude).toHaveLength(3);
  });

  it('caps what it sends and changes its signature only with the taste', () => {
    const history = Array.from({ length: 60 }, (_, n) => ({
      track: track(`t${n}`, `Song ${n}`, `Artist ${n}`),
      playedAt: NOW - n * 1000,
    }));
    const taste = buildTaste(history, [], NOW);
    expect(taste?.seeds).toHaveLength(4);
    expect(taste?.artists).toHaveLength(4);
    expect(taste?.exclude).toHaveLength(30);
    expect(buildTaste(history, [], NOW + 1000)?.signature).toBe(taste?.signature);
  });

  it('ignores entries that are not YouTube tracks', () => {
    const history = [{ track: { ...track('x', 'Odd', 'A'), id: 'local-file' }, playedAt: NOW }];
    expect(buildTaste(history, [], NOW)).toBeNull();
  });
});

describe('describeTaste', () => {
  it('names two artists and the most telling genre', () => {
    expect(
      describeTaste({ artists: ['Đen', 'MIN', 'Binz'], genres: ['V-Pop', 'Rap / Hip-Hop'] }),
    ).toBe('Đen, MIN · Rap / Hip-Hop');
    expect(describeTaste({ artists: [], genres: ['V-Pop'] })).toBe('V-Pop');
  });
});
