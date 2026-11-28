import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import { EMPTY_LIBRARY, type LibraryData } from './model';
import { exportLibrary, importSummary, mergeLibraries, parseLibraryFile } from './transfer';

const track = (id: string): Track => ({
  id,
  title: id,
  artist: 'A',
  thumbnail: null,
  duration: 100,
});

const library = (patch: Partial<LibraryData>): LibraryData => ({ ...EMPTY_LIBRARY, ...patch });

describe('export and parse', () => {
  it('round-trips favourites, history and playlists but not search terms', () => {
    const data = library({
      favorites: [track('a')],
      history: [{ track: track('b'), playedAt: 5 }],
      playlists: [{ id: 'p', name: 'P', createdAt: 1, tracks: [track('c')] }],
      recentSearches: ['private'],
    });
    const file = exportLibrary(data, 1000);
    expect(file).not.toContain('private');
    expect(parseLibraryFile(file)).toEqual({ ...data, recentSearches: [] });
  });

  it('reads files exported before the app was renamed', () => {
    const file = exportLibrary(library({ favorites: [track('a')] }), 1000).replace(
      'musify-library',
      'aurora-library',
    );
    expect(parseLibraryFile(file)?.favorites).toEqual([track('a')]);
  });

  it('rejects files that are not library exports', () => {
    expect(parseLibraryFile('not json')).toBeNull();
    expect(parseLibraryFile('{"favorites":[]}')).toBeNull();
    expect(parseLibraryFile('[]')).toBeNull();
  });
});

describe('mergeLibraries', () => {
  it('adds new favourites after existing ones without duplicates', () => {
    const merged = mergeLibraries(
      library({ favorites: [track('a'), track('b')] }),
      library({ favorites: [track('b'), track('c')] }),
    );
    expect(merged.favorites.map((item) => item.id)).toEqual(['a', 'b', 'c']);
  });

  it('keeps the most recent play of each track, newest first', () => {
    const merged = mergeLibraries(
      library({ history: [{ track: track('a'), playedAt: 10 }] }),
      library({
        history: [
          { track: track('a'), playedAt: 30 },
          { track: track('b'), playedAt: 20 },
        ],
      }),
    );
    expect(merged.history.map((entry) => [entry.track.id, entry.playedAt])).toEqual([
      ['a', 30],
      ['b', 20],
    ]);
  });

  it('merges playlists with the same id and appends the rest', () => {
    const merged = mergeLibraries(
      library({ playlists: [{ id: 'p', name: 'Mine', createdAt: 1, tracks: [track('a')] }] }),
      library({
        playlists: [
          { id: 'p', name: 'Theirs', createdAt: 9, tracks: [track('a'), track('b')] },
          { id: 'q', name: 'New', createdAt: 2, tracks: [] },
        ],
      }),
    );
    expect(merged.playlists.map((playlist) => playlist.name)).toEqual(['Mine', 'New']);
    expect(merged.playlists[0]?.tracks.map((item) => item.id)).toEqual(['a', 'b']);
  });

  it('never imports search terms', () => {
    const merged = mergeLibraries(
      library({ recentSearches: ['mine'] }),
      library({ recentSearches: ['theirs'] }),
    );
    expect(merged.recentSearches).toEqual(['mine']);
  });
});

describe('importSummary', () => {
  it('says what was added, or that nothing was', () => {
    const before = library({ favorites: [track('a')] });
    expect(importSummary(before, before)).toContain('không có gì mới');
    const after = library({
      favorites: [track('a'), track('b')],
      playlists: [{ id: 'p', name: 'P', createdAt: 1, tracks: [] }],
    });
    expect(importSummary(before, after)).toBe('Đã thêm 1 bài yêu thích và 1 playlist.');
  });
});
