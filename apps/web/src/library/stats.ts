/**
 * Listening statistics kept on the device: how often each track has been
 * played, and what that adds up to. Pure; the store persists it.
 */

import type { Track } from '@/lib/api';
import { storable } from './model';

export interface PlayStat {
  track: Track;
  count: number;
  firstPlayedAt: number;
  lastPlayedAt: number;
}

/** Tracks remembered; beyond this the ones not heard for longest are forgotten. */
export const STATS_LIMIT = 1000;
/** A track counts as played once this much of it has been heard… */
const PLAY_THRESHOLD_SECONDS = 30;
/** …or half of it, for tracks shorter than a minute. */
const PLAY_THRESHOLD_FRACTION = 0.5;

/** Whether the listener has heard enough of a track for it to count. A skip does not. */
export function countsAsPlay(position: number, duration: number): boolean {
  const threshold =
    Number.isFinite(duration) && duration > 0
      ? Math.min(PLAY_THRESHOLD_SECONDS, duration * PLAY_THRESHOLD_FRACTION)
      : PLAY_THRESHOLD_SECONDS;
  return position >= threshold;
}

/** Adds one play of `track`. Most recently played first. */
export function countPlay(stats: readonly PlayStat[], track: Track, at: number): PlayStat[] {
  const known = stats.find((stat) => stat.track.id === track.id);
  const entry: PlayStat = known
    ? { ...known, track: storable(track), count: known.count + 1, lastPlayedAt: at }
    : { track: storable(track), count: 1, firstPlayedAt: at, lastPlayedAt: at };
  return [entry, ...stats.filter((stat) => stat.track.id !== track.id)].slice(0, STATS_LIMIT);
}

export interface ListeningSummary {
  plays: number;
  /** Plays multiplied by track length; tracks of unknown length add nothing. */
  seconds: number;
  tracks: number;
  artists: number;
  /** When counting began, or null with nothing counted. */
  since: number | null;
}

/** Everyone credited on a track: "MIN, Trúc Nhân" and "A ft. B" are two artists each. */
export function creditedArtists(credit: string): string[] {
  return credit
    .split(/,|&|\bft\.?|\bfeat\.?|\bx\b/i)
    .map((name) => name.trim())
    .filter(Boolean);
}

/**
 * One key per artist however the credit is spelled. YouTube credits the same
 * person as "Đen" on one upload and "Den" on another; accents, the đ and case
 * are set aside. Artists whose names differ only by accents are rare enough
 * that merging them is the smaller mistake.
 */
export function artistKey(name: string): string {
  return name
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .replace(/[đĐ]/g, 'd')
    .toLowerCase()
    .replace(/\s+/g, ' ')
    .trim();
}

/** Counts the spellings of one artist; the most heard one is shown, accents winning a tie. */
export class Spellings {
  private readonly counts = new Map<string, number>();

  add(name: string, plays: number): void {
    this.counts.set(name, (this.counts.get(name) ?? 0) + plays);
  }

  get best(): string {
    // Whatever is left once printable ASCII is taken out: letters with accents, đ.
    const accents = (name: string) => name.replace(/[ -~]/g, '').length;
    let best = '';
    let bestCount = -1;
    for (const [name, count] of this.counts) {
      if (count > bestCount || (count === bestCount && accents(name) > accents(best))) {
        best = name;
        bestCount = count;
      }
    }
    return best;
  }
}

export function summarize(stats: readonly PlayStat[]): ListeningSummary {
  const artists = new Set<string>();
  let plays = 0;
  let seconds = 0;
  let since: number | null = null;
  for (const stat of stats) {
    plays += stat.count;
    seconds += stat.count * (stat.track.duration ?? 0);
    for (const name of creditedArtists(stat.track.artist)) artists.add(artistKey(name));
    if (since === null || stat.firstPlayedAt < since) since = stat.firstPlayedAt;
  }
  return { plays, seconds, tracks: stats.length, artists: artists.size, since };
}

/** Most played first; between equals, the one heard most recently. */
export function topTracks(stats: readonly PlayStat[], limit: number): PlayStat[] {
  return [...stats]
    .sort((a, b) => b.count - a.count || b.lastPlayedAt - a.lastPlayedAt)
    .slice(0, limit);
}

export interface ArtistStat {
  name: string;
  plays: number;
}

/** Plays per credited artist, most played first. Names differing only in case are one artist. */
export function topArtists(stats: readonly PlayStat[], limit: number): ArtistStat[] {
  const byKey = new Map<string, { plays: number; spellings: Spellings }>();
  for (const stat of stats) {
    for (const name of creditedArtists(stat.track.artist)) {
      const key = artistKey(name);
      const known = byKey.get(key) ?? { plays: 0, spellings: new Spellings() };
      known.plays += stat.count;
      known.spellings.add(name, stat.count);
      byKey.set(key, known);
    }
  }
  return [...byKey.values()]
    .map(({ plays, spellings }) => ({ name: spellings.best, plays }))
    .sort((a, b) => b.plays - a.plays || a.name.localeCompare(b.name, 'vi'))
    .slice(0, limit);
}

/** "45 phút", "3 giờ 20 phút", "2 ngày 4 giờ". */
export function formatListening(seconds: number): string {
  const minutes = Math.floor(Math.max(0, seconds) / 60);
  if (minutes < 60) return `${minutes} phút`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 === 0 ? `${hours} giờ` : `${hours} giờ ${minutes % 60} phút`;
  const days = Math.floor(hours / 24);
  return hours % 24 === 0 ? `${days} ngày` : `${days} ngày ${hours % 24} giờ`;
}

/** Rebuilds stats from storage, dropping anything that does not hold up. */
export function sanitizeStats(raw: unknown): PlayStat[] {
  if (!Array.isArray(raw)) return [];
  const stats: PlayStat[] = [];
  for (const item of raw) {
    if (typeof item !== 'object' || item === null) continue;
    const { track, count, firstPlayedAt, lastPlayedAt } = item as Record<string, unknown>;
    if (typeof track !== 'object' || track === null) continue;
    const { id, title, artist, thumbnail, duration } = track as Record<string, unknown>;
    if (typeof id !== 'string' || typeof title !== 'string') continue;
    if (typeof count !== 'number' || !Number.isFinite(count) || count < 1) continue;
    const last = typeof lastPlayedAt === 'number' ? lastPlayedAt : 0;
    stats.push({
      track: {
        id,
        title,
        artist: typeof artist === 'string' ? artist : '',
        thumbnail: typeof thumbnail === 'string' ? thumbnail : null,
        duration: typeof duration === 'number' ? duration : null,
      },
      count: Math.floor(count),
      firstPlayedAt: typeof firstPlayedAt === 'number' ? firstPlayedAt : last,
      lastPlayedAt: last,
    });
  }
  return stats.slice(0, STATS_LIMIT);
}

/**
 * The year Wrap-Up is in season for: December shows the year ending, January
 * the one just ended. Null the rest of the time.
 */
export function wrapUpSeason(now: Date): number | null {
  if (now.getMonth() === 11) return now.getFullYear();
  if (now.getMonth() === 0) return now.getFullYear() - 1;
  return null;
}

/** The tracks heard most often in a list of timed plays, most first; ties go to the latest heard. */
export function mostPlayed(plays: readonly { track: Track; at: number }[], limit: number): Track[] {
  const tally = new Map<string, { track: Track; count: number; last: number }>();
  for (const { track, at } of plays) {
    const known = tally.get(track.id);
    if (known) {
      known.count += 1;
      if (at >= known.last) {
        known.track = track;
        known.last = at;
      }
    } else {
      tally.set(track.id, { track, count: 1, last: at });
    }
  }
  return [...tally.values()]
    .sort((a, b) => b.count - a.count || b.last - a.last)
    .slice(0, limit)
    .map((entry) => entry.track);
}
