import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import type { Playlist } from '@/library/model';
import {
  EMPTY_SYNCED_LIBRARY,
  mergeLibrary,
  mergeList,
  mergeSettings,
  parseSyncedSettings,
  type SyncedLibrary,
} from './merge';

const track = (id: string, title = id): Track => ({
  id,
  title,
  artist: 'A',
  thumbnail: null,
  duration: 200,
});

const ids = (tracks: readonly Track[]) => tracks.map((item) => item.id);
const byId = (item: string) => item;

describe('mergeList', () => {
  it('keeps what one side added and drops what one side removed', () => {
    const base = ['a', 'b', 'c'];
    // Here: removed b, added d. There: removed c, added e.
    const merged = mergeList(base, ['d', 'a', 'c'], ['e', 'a', 'b'], byId, { additions: 'first' });
    expect(merged).toEqual(['e', 'd', 'a']);
  });

  it('keeps everything from both sides on a first sync', () => {
    expect(mergeList(null, ['a', 'b'], ['b', 'c'], byId, { additions: 'last' })).toEqual([
      'a',
      'b',
      'c',
    ]);
  });

  it('keeps an item both sides removed out', () => {
    expect(mergeList(['a', 'b'], ['a'], ['a'], byId, { additions: 'last' })).toEqual(['a']);
  });
});

describe('mergeLibrary', () => {
  const playlist = (id: string, name: string, tracks: Track[], createdAt = 1): Playlist => ({
    id,
    name,
    createdAt,
    tracks,
  });

  it('merges favourites, history and playlists from two devices', () => {
    const base: SyncedLibrary = {
      favorites: [track('a'), track('b')],
      history: [{ track: track('a'), playedAt: 10 }],
      playlists: [playlist('p1', 'Chill', [track('a')])],
    };
    const local: SyncedLibrary = {
      favorites: [track('n'), track('a')], // added n, removed b
      history: [
        { track: track('n'), playedAt: 30 },
        { track: track('a'), playedAt: 10 },
      ],
      playlists: [playlist('p1', 'Chill', [track('a'), track('x')])],
    };
    const remote: SyncedLibrary = {
      favorites: [track('r'), track('a'), track('b')], // added r
      history: [
        { track: track('a'), playedAt: 40 },
        { track: track('r'), playedAt: 20 },
      ],
      playlists: [
        playlist('p2', 'Mới', [], 5),
        playlist('p1', 'Chill tối', [track('a'), track('y')]),
      ],
    };
    const merged = mergeLibrary(base, local, remote);
    expect(ids(merged.favorites)).toEqual(['r', 'n', 'a']);
    expect(merged.history.map((entry) => [entry.track.id, entry.playedAt])).toEqual([
      ['a', 40],
      ['n', 30],
      ['r', 20],
    ]);
    expect(merged.playlists.map((item) => item.id)).toEqual(['p2', 'p1']);
    const chill = merged.playlists[1];
    expect(chill?.name).toBe('Chill tối');
    expect(ids(chill?.tracks ?? [])).toEqual(['a', 'x', 'y']);
  });

  it('removes a playlist deleted on either side', () => {
    const base = { ...EMPTY_SYNCED_LIBRARY, playlists: [playlist('p1', 'A', [])] };
    const local = { ...EMPTY_SYNCED_LIBRARY };
    const remote = { ...EMPTY_SYNCED_LIBRARY, playlists: [playlist('p1', 'A đổi tên', [])] };
    expect(mergeLibrary(base, local, remote).playlists).toEqual([]);
  });

  it('clearing the history on one device clears it everywhere', () => {
    const history = [{ track: track('a'), playedAt: 10 }];
    const base = { ...EMPTY_SYNCED_LIBRARY, history };
    const remote = { ...EMPTY_SYNCED_LIBRARY, history };
    expect(mergeLibrary(base, EMPTY_SYNCED_LIBRARY, remote).history).toEqual([]);
  });

  it('a device signing in for the first time adds its library to the account', () => {
    const local = { ...EMPTY_SYNCED_LIBRARY, favorites: [track('mine')] };
    const remote = { ...EMPTY_SYNCED_LIBRARY, favorites: [track('theirs')] };
    expect(ids(mergeLibrary(null, local, remote).favorites)).toEqual(['theirs', 'mine']);
  });
});

describe('mergeSettings', () => {
  it('takes each setting from the side that changed it', () => {
    const base = { 'theme.mode': 'dark', 'theme.accent': 'artwork', 'glass.clarity': 0.5 };
    const local = { ...base, 'theme.mode': 'light' };
    const remote = { ...base, 'theme.accent': 'rose', 'glass.clarity': 0.8 };
    expect(mergeSettings(base, local, remote)).toEqual({
      'theme.mode': 'light',
      'theme.accent': 'rose',
      'glass.clarity': 0.8,
    });
  });

  it('this device wins when both changed the same setting', () => {
    const base = { 'theme.mode': 'dark' };
    expect(mergeSettings(base, { 'theme.mode': 'light' }, { 'theme.mode': 'midnight' })).toEqual({
      'theme.mode': 'light',
    });
  });

  it('reads only plain values from the server', () => {
    expect(parseSyncedSettings({ a: 1, b: 'x', c: { nested: true }, d: null, e: NaN })).toEqual({
      a: 1,
      b: 'x',
      d: null,
    });
    expect(parseSyncedSettings([1, 2])).toEqual({});
  });
});
