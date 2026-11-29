/** Sorting and filtering a list of tracks for the library's views. Pure. */

import type { Track } from '@/lib/api';
import { matchesText } from '@/lib/format';
import type { PlayStat } from './stats';

export type SortKey = 'added' | 'title' | 'artist' | 'recent' | 'plays' | 'length';
export type SortDirection = 'asc' | 'desc';
export type ListView = 'grid' | 'list' | 'detail';

export const SORT_LABELS: Record<SortKey, string> = {
  added: 'Ngày thêm',
  title: 'Tên bài',
  artist: 'Nghệ sĩ',
  recent: 'Nghe gần nhất',
  plays: 'Số lần nghe',
  length: 'Thời lượng',
};

/** Which way each key reads naturally first: newest, A–Z, most. */
export const NATURAL_DIRECTION: Record<SortKey, SortDirection> = {
  added: 'desc',
  title: 'asc',
  artist: 'asc',
  recent: 'desc',
  plays: 'desc',
  length: 'asc',
};

const collator = new Intl.Collator('vi', { sensitivity: 'base', numeric: true });

export interface SortableList {
  tracks: readonly Track[];
  /** Play counts by track id. */
  stats: ReadonlyMap<string, PlayStat>;
  /**
   * How the list stores its order: favourites keep the newest first, playlists
   * the oldest first. Either way, the stored order is the order of adding.
   */
  storedNewestFirst: boolean;
}

/**
 * Sorted copy of the list. "Date added" is the stored order; ties in every
 * other key fall back to it, so equal entries never jump around.
 */
export function sortTracks(list: SortableList, key: SortKey, direction: SortDirection): Track[] {
  const addedRank = new Map(
    list.tracks.map((track, index) => [
      track.id,
      list.storedNewestFirst ? list.tracks.length - index : index,
    ]),
  );
  const added = (track: Track) => addedRank.get(track.id) ?? 0;
  const count = (track: Track) => list.stats.get(track.id)?.count ?? 0;
  const last = (track: Track) => list.stats.get(track.id)?.lastPlayedAt ?? 0;
  const compare: Record<SortKey, (a: Track, b: Track) => number> = {
    added: (a, b) => added(a) - added(b),
    title: (a, b) => collator.compare(a.title, b.title),
    artist: (a, b) => collator.compare(a.artist, b.artist) || collator.compare(a.title, b.title),
    recent: (a, b) => last(a) - last(b),
    plays: (a, b) => count(a) - count(b),
    length: (a, b) => (a.duration ?? 0) - (b.duration ?? 0),
  };
  const sign = direction === 'asc' ? 1 : -1;
  return [...list.tracks].sort(
    (a, b) => sign * compare[key](a, b) || (added(b) - added(a)) * (key === 'added' ? 0 : 1),
  );
}

/** Tracks whose title or artist contain the text, accents ignored. */
export function filterTracks(tracks: readonly Track[], text: string): Track[] {
  const query = text.trim();
  return query
    ? tracks.filter((track) => matchesText(`${track.title} ${track.artist}`, query))
    : [...tracks];
}
