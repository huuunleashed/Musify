/**
 * Combining a device's library and settings with the account's copy. Pure.
 *
 * Three-way: besides this device's version (`local`) and the account's
 * (`remote`) there is the version both last agreed on (`base`). That is what
 * tells an addition on one side from a deletion on the other: a track missing
 * from `local` but present in `base` was removed here, one missing from `base`
 * was added there. Without a base (the first sync of a device) everything on
 * either side is kept.
 */

import type { Track } from '@/lib/api';
import {
  HISTORY_LIMIT,
  sanitizeLibrary,
  type HistoryEntry,
  type LibraryData,
  type Playlist,
} from '@/library/model';

/** What the account keeps of a library: not the recent searches, which stay per device. */
export type SyncedLibrary = Pick<LibraryData, 'favorites' | 'history' | 'playlists'>;

export const EMPTY_SYNCED_LIBRARY: SyncedLibrary = { favorites: [], history: [], playlists: [] };

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The side that changed a value since `base`; this device's when both did. */
function pickChanged<T>(base: T | undefined, local: T, remote: T): T {
  if (base === undefined) return local;
  return same(local, base) ? remote : local;
}

/**
 * Merges three versions of a list of things with ids. Kept: whatever both
 * sides have, and whatever one side added. Dropped: whatever one side removed.
 * Order follows this device; the other side's additions go first or last.
 */
export function mergeList<T>(
  base: readonly T[] | null,
  local: readonly T[],
  remote: readonly T[],
  key: (item: T) => string,
  options: {
    additions: 'first' | 'last';
    /** Combines an item both sides have; by default the side that changed it wins. */
    combine?: (base: T | undefined, local: T, remote: T) => T;
  },
): T[] {
  const baseById = new Map((base ?? []).map((item) => [key(item), item]));
  const remoteById = new Map(remote.map((item) => [key(item), item]));
  const localIds = new Set(local.map(key));
  const combine = options.combine ?? pickChanged;

  const kept = local.flatMap((item) => {
    const id = key(item);
    const theirs = remoteById.get(id);
    if (theirs !== undefined) return [combine(baseById.get(id), item, theirs)];
    // Missing over there: removed there if they had it before, else new here.
    return baseById.has(id) ? [] : [item];
  });
  const added = remote.filter((item) => {
    const id = key(item);
    return !localIds.has(id) && !baseById.has(id);
  });
  return options.additions === 'first' ? [...added, ...kept] : [...kept, ...added];
}

const trackId = (track: Track) => track.id;

function mergePlaylist(base: Playlist | undefined, local: Playlist, remote: Playlist): Playlist {
  return {
    id: local.id,
    name: pickChanged(base?.name, local.name, remote.name),
    createdAt: Math.min(local.createdAt, remote.createdAt),
    tracks: mergeList(base?.tracks ?? null, local.tracks, remote.tracks, trackId, {
      additions: 'last',
    }),
  };
}

function laterPlay(_base: HistoryEntry | undefined, local: HistoryEntry, remote: HistoryEntry) {
  return remote.playedAt > local.playedAt ? remote : local;
}

export function mergeLibrary(
  base: SyncedLibrary | null,
  local: SyncedLibrary,
  remote: SyncedLibrary,
): SyncedLibrary {
  return {
    // Newest first on both devices, so the other side's new favourites lead.
    favorites: mergeList(base?.favorites ?? null, local.favorites, remote.favorites, trackId, {
      additions: 'first',
    }),
    history: mergeList(
      base?.history ?? null,
      local.history,
      remote.history,
      (entry) => entry.track.id,
      { additions: 'first', combine: laterPlay },
    )
      .sort((a, b) => b.playedAt - a.playedAt)
      .slice(0, HISTORY_LIMIT),
    playlists: mergeList(
      base?.playlists ?? null,
      local.playlists,
      remote.playlists,
      (playlist) => playlist.id,
      { additions: 'first', combine: mergePlaylist },
    ),
  };
}

/** A library as the server stored it, cleaned like anything read from storage. */
export function parseSyncedLibrary(raw: unknown): SyncedLibrary {
  const { favorites, history, playlists } = sanitizeLibrary(raw);
  return { favorites, history, playlists };
}

// --- Settings ----------------------------------------------------------------

/** Flat keys, one per setting, so each merges on its own. */
export type SyncedSettings = Record<string, string | number | boolean | null>;

/** Per setting: whichever side changed it since the base; this device's if both did. */
export function mergeSettings(
  base: SyncedSettings | null,
  local: SyncedSettings,
  remote: SyncedSettings,
): SyncedSettings {
  const merged: SyncedSettings = { ...remote };
  for (const [key, value] of Object.entries(local)) {
    const theirs = remote[key];
    merged[key] = theirs === undefined ? value : pickChanged(base?.[key], value, theirs);
  }
  return merged;
}

export function parseSyncedSettings(raw: unknown): SyncedSettings {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return {};
  const settings: SyncedSettings = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (
      value === null ||
      typeof value === 'string' ||
      typeof value === 'boolean' ||
      (typeof value === 'number' && Number.isFinite(value))
    ) {
      settings[key] = value;
    }
  }
  return settings;
}

export const isSame = same;
