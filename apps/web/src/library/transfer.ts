/**
 * Moving a library between devices as a file: export everything to JSON,
 * import by merging — nothing already on the device is lost.
 */

import { HISTORY_LIMIT, sanitizeLibrary, type LibraryData } from './model';
import { FORMER_LIBRARY_FORMAT } from '@/lib/formerNames';

const FORMAT = 'musify-library';
const VERSION = 1;

export function exportLibrary(data: LibraryData, exportedAt: number): string {
  const { favorites, history, playlists } = data;
  return JSON.stringify(
    { format: FORMAT, version: VERSION, exportedAt, favorites, history, playlists },
    null,
    2,
  );
}

/** Reads an exported file. Null if it is not a library export at all. */
export function parseLibraryFile(text: string): LibraryData | null {
  try {
    const value = JSON.parse(text) as Record<string, unknown>;
    if (value.format !== FORMAT && value.format !== FORMER_LIBRARY_FORMAT) return null;
    return sanitizeLibrary(value);
  } catch {
    return null;
  }
}

/**
 * Combines two libraries. Existing entries win on conflicts and keep their
 * order; new ones are added after them. Playlists with the same id are merged
 * track by track.
 */
export function mergeLibraries(existing: LibraryData, incoming: LibraryData): LibraryData {
  const favoriteIds = new Set(existing.favorites.map((track) => track.id));
  const favorites = [
    ...existing.favorites,
    ...incoming.favorites.filter((track) => !favoriteIds.has(track.id)),
  ];

  // One entry per track, keeping whichever play was more recent.
  const latest = new Map<string, LibraryData['history'][number]>();
  for (const entry of [...existing.history, ...incoming.history]) {
    const seen = latest.get(entry.track.id);
    if (!seen || entry.playedAt > seen.playedAt) latest.set(entry.track.id, entry);
  }
  const history = [...latest.values()]
    .sort((a, b) => b.playedAt - a.playedAt)
    .slice(0, HISTORY_LIMIT);

  const playlists = existing.playlists.map((playlist) => {
    const other = incoming.playlists.find((candidate) => candidate.id === playlist.id);
    if (!other) return playlist;
    const ids = new Set(playlist.tracks.map((track) => track.id));
    return {
      ...playlist,
      tracks: [...playlist.tracks, ...other.tracks.filter((track) => !ids.has(track.id))],
    };
  });
  const playlistIds = new Set(existing.playlists.map((playlist) => playlist.id));
  playlists.push(...incoming.playlists.filter((playlist) => !playlistIds.has(playlist.id)));

  return { favorites, history, playlists, recentSearches: existing.recentSearches };
}

/** What an import added, for the confirmation message. */
export function importSummary(before: LibraryData, after: LibraryData): string {
  const favorites = after.favorites.length - before.favorites.length;
  const playlists = after.playlists.length - before.playlists.length;
  if (favorites === 0 && playlists === 0) return 'Thư viện đã có đủ, không có gì mới để thêm.';
  return `Đã thêm ${favorites} bài yêu thích và ${playlists} playlist.`;
}
