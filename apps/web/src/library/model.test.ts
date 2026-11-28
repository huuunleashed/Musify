import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  addAllToPlaylist,
  addToPlaylist,
  cleanPlaylistName,
  EMPTY_LIBRARY,
  HISTORY_LIMIT,
  recordPlay,
  rememberSearch,
  removeFromPlaylist,
  sanitizeLibrary,
  toggleFavorite,
  type Playlist,
} from './model';

const track = (id: string, extra: Partial<Track> = {}): Track => ({
  id,
  title: `Title ${id}`,
  artist: 'Artist',
  thumbnail: null,
  duration: 200,
  ...extra,
});

describe('favourites', () => {
  it('adds to the front without chart-only fields, and removes on a second toggle', () => {
    const once = toggleFavorite([track('a')], track('b', { rank: 3, durationLabel: '3:20' }));
    expect(once.map((item) => item.id)).toEqual(['b', 'a']);
    expect(once[0]).not.toHaveProperty('rank');
    expect(toggleFavorite(once, track('b')).map((item) => item.id)).toEqual(['a']);
  });
});

describe('history', () => {
  it('moves a replayed track to the front instead of duplicating it', () => {
    const history = recordPlay(
      recordPlay(recordPlay([], track('a'), 1), track('b'), 2),
      track('a'),
      3,
    );
    expect(history.map((entry) => [entry.track.id, entry.playedAt])).toEqual([
      ['a', 3],
      ['b', 2],
    ]);
  });

  it('is capped', () => {
    let history = recordPlay([], track('0'), 0);
    for (let i = 1; i <= HISTORY_LIMIT + 5; i += 1)
      history = recordPlay(history, track(String(i)), i);
    expect(history).toHaveLength(HISTORY_LIMIT);
    expect(history[0]?.track.id).toBe(String(HISTORY_LIMIT + 5));
  });
});

describe('playlists', () => {
  const playlists: Playlist[] = [
    { id: 'p1', name: 'One', createdAt: 1, tracks: [track('a')] },
    { id: 'p2', name: 'Two', createdAt: 2, tracks: [] },
  ];

  it('adds a track once, only to the chosen playlist', () => {
    const next = addToPlaylist(addToPlaylist(playlists, 'p1', track('b')), 'p1', track('b'));
    expect(next[0]?.tracks.map((item) => item.id)).toEqual(['a', 'b']);
    expect(next[1]).toBe(playlists[1]);
  });

  it('adds many tracks at once, skipping any already there or repeated', () => {
    const next = addAllToPlaylist(playlists, 'p1', [
      track('a'),
      track('b'),
      track('c'),
      track('b'),
    ]);
    expect(next[0]?.tracks.map((item) => item.id)).toEqual(['a', 'b', 'c']);
    expect(next[1]).toBe(playlists[1]);
    // Nothing new: the playlist is left as it was.
    expect(addAllToPlaylist(playlists, 'p1', [track('a')])[0]).toBe(playlists[0]);
  });

  it('removes a track', () => {
    expect(removeFromPlaylist(playlists, 'p1', 'a')[0]?.tracks).toEqual([]);
  });

  it('normalises names', () => {
    expect(cleanPlaylistName('  Nhạc   buổi  sáng ')).toBe('Nhạc buổi sáng');
    expect(cleanPlaylistName('x'.repeat(200))).toHaveLength(80);
  });
});

describe('recent searches', () => {
  it('keeps the latest spelling, ignoring case, and skips blanks', () => {
    expect(rememberSearch(['Sơn Tùng', 'mck'], 'sơn tùng')).toEqual(['sơn tùng', 'mck']);
    expect(rememberSearch(['mck'], '   ')).toEqual(['mck']);
  });
});

describe('sanitizeLibrary', () => {
  it('returns an empty library for junk', () => {
    expect(sanitizeLibrary(null)).toEqual(EMPTY_LIBRARY);
    expect(sanitizeLibrary('nope')).toEqual(EMPTY_LIBRARY);
    expect(sanitizeLibrary({ favorites: 'x', history: 4 })).toEqual(EMPTY_LIBRARY);
  });

  it('keeps valid entries and drops malformed ones', () => {
    const clean = sanitizeLibrary({
      favorites: [track('a'), { id: 5 }, null, { id: 'b', title: 'B' }],
      history: [{ track: track('a'), playedAt: 9 }, { track: track('c') }, 'x'],
      playlists: [{ id: 'p', name: 'P', tracks: [track('a'), {}] }, { name: 'no id' }],
      recentSearches: ['ok', 7],
    });
    expect(clean.favorites.map((item) => item.id)).toEqual(['a', 'b']);
    expect(clean.favorites[1]).toMatchObject({ artist: '', thumbnail: null, duration: null });
    expect(clean.history).toHaveLength(1);
    expect(clean.playlists).toEqual([
      { id: 'p', name: 'P', createdAt: 0, tracks: [clean.favorites[0]] },
    ]);
    expect(clean.recentSearches).toEqual(['ok']);
  });
});
