/** Pure library operations: favourites, listening history and playlists. */

import type { Track } from '@/lib/api';

export interface HistoryEntry {
  track: Track;
  /** Epoch milliseconds. */
  playedAt: number;
}

export interface Playlist {
  id: string;
  name: string;
  createdAt: number;
  tracks: Track[];
}

export interface LibraryData {
  favorites: Track[];
  history: HistoryEntry[];
  playlists: Playlist[];
  recentSearches: string[];
}

export const EMPTY_LIBRARY: LibraryData = {
  favorites: [],
  history: [],
  playlists: [],
  recentSearches: [],
};

export const HISTORY_LIMIT = 200;
export const RECENT_SEARCH_LIMIT = 8;
const PLAYLIST_NAME_LIMIT = 80;

/** Only the fields the library needs, so stored tracks do not carry chart ranks. */
export function storable(track: Track): Track {
  return {
    id: track.id,
    title: track.title,
    artist: track.artist,
    thumbnail: track.thumbnail,
    duration: track.duration,
  };
}

/** Adds to the front, or removes if it is already a favourite. */
export function toggleFavorite(favorites: readonly Track[], track: Track): Track[] {
  return favorites.some((item) => item.id === track.id)
    ? favorites.filter((item) => item.id !== track.id)
    : [storable(track), ...favorites];
}

/** Newest first, one entry per track, capped. */
export function recordPlay(
  history: readonly HistoryEntry[],
  track: Track,
  playedAt: number,
): HistoryEntry[] {
  return [
    { track: storable(track), playedAt },
    ...history.filter((entry) => entry.track.id !== track.id),
  ].slice(0, HISTORY_LIMIT);
}

export function cleanPlaylistName(name: string): string {
  return name.trim().replace(/\s+/g, ' ').slice(0, PLAYLIST_NAME_LIMIT);
}

export function addToPlaylist(
  playlists: readonly Playlist[],
  playlistId: string,
  track: Track,
): Playlist[] {
  return playlists.map((playlist) =>
    playlist.id !== playlistId || playlist.tracks.some((item) => item.id === track.id)
      ? playlist
      : { ...playlist, tracks: [...playlist.tracks, storable(track)] },
  );
}

/** Adds every track not already in the playlist, in order, once each. */
export function addAllToPlaylist(
  playlists: readonly Playlist[],
  playlistId: string,
  tracks: readonly Track[],
): Playlist[] {
  return playlists.map((playlist) => {
    if (playlist.id !== playlistId) return playlist;
    const present = new Set(playlist.tracks.map((track) => track.id));
    const added = tracks.filter((track) => {
      if (present.has(track.id)) return false;
      present.add(track.id);
      return true;
    });
    return added.length === 0
      ? playlist
      : { ...playlist, tracks: [...playlist.tracks, ...added.map(storable)] };
  });
}

export function removeFromPlaylist(
  playlists: readonly Playlist[],
  playlistId: string,
  trackId: string,
): Playlist[] {
  return playlists.map((playlist) =>
    playlist.id === playlistId
      ? { ...playlist, tracks: playlist.tracks.filter((track) => track.id !== trackId) }
      : playlist,
  );
}

/** Most recent first, case-insensitively unique, capped. */
export function rememberSearch(recent: readonly string[], term: string): string[] {
  const clean = term.trim();
  if (!clean) return [...recent];
  const key = clean.toLocaleLowerCase('vi');
  return [clean, ...recent.filter((item) => item.toLocaleLowerCase('vi') !== key)].slice(
    0,
    RECENT_SEARCH_LIMIT,
  );
}

const isTrack = (value: unknown): value is Track => {
  if (typeof value !== 'object' || value === null) return false;
  const track = value as Record<string, unknown>;
  return typeof track.id === 'string' && typeof track.title === 'string';
};

/**
 * Rebuilds library data from whatever was in storage. Anything malformed is
 * dropped rather than trusted: storage can be edited, truncated or from an
 * older build.
 */
export function sanitizeLibrary(raw: unknown): LibraryData {
  if (typeof raw !== 'object' || raw === null) return EMPTY_LIBRARY;
  const data = raw as Record<string, unknown>;
  const list = (value: unknown): unknown[] => (Array.isArray(value) ? value : []);
  const track = (value: Track): Track => ({
    ...storable(value),
    artist: typeof value.artist === 'string' ? value.artist : '',
    thumbnail: typeof value.thumbnail === 'string' ? value.thumbnail : null,
    duration: typeof value.duration === 'number' ? value.duration : null,
  });

  return {
    favorites: list(data.favorites).filter(isTrack).map(track),
    history: list(data.history)
      .filter(
        (entry): entry is HistoryEntry =>
          typeof entry === 'object' &&
          entry !== null &&
          isTrack((entry as HistoryEntry).track) &&
          typeof (entry as HistoryEntry).playedAt === 'number',
      )
      .map((entry) => ({ track: track(entry.track), playedAt: entry.playedAt }))
      .slice(0, HISTORY_LIMIT),
    playlists: list(data.playlists)
      .filter(
        (playlist): playlist is Playlist =>
          typeof playlist === 'object' &&
          playlist !== null &&
          typeof (playlist as Playlist).id === 'string' &&
          typeof (playlist as Playlist).name === 'string',
      )
      .map((playlist) => ({
        id: playlist.id,
        name: playlist.name,
        createdAt: typeof playlist.createdAt === 'number' ? playlist.createdAt : 0,
        tracks: list(playlist.tracks).filter(isTrack).map(track),
      })),
    recentSearches: list(data.recentSearches)
      .filter((term): term is string => typeof term === 'string')
      .slice(0, RECENT_SEARCH_LIMIT),
  };
}
