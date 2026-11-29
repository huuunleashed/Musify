/**
 * Playlists Musify makes for the listener from what they play, and the week in
 * numbers. Pure: the home page and the mix page feed it the library, the play
 * counts and the play log.
 */

import type { Track } from '@/lib/api';
import { artistKey, creditedArtists, type PlayStat } from '@/library/stats';

const DAY = 24 * 60 * 60 * 1000;

export type MixKind = 'discover' | 'repeat' | 'favorites' | 'throwback' | 'artist';

export interface MixCard {
  /** Path segment: `discover`, `artist-<name>`… */
  id: string;
  kind: MixKind;
  title: string;
  /** What it is made from, in a line. */
  subtitle: string;
  /** Tracks known before anything is fetched: for the cover, and for local mixes all of it. */
  tracks: Track[];
  /** For an artist mix: the artist's name. */
  artist?: string;
}

/** Shuffles the same way all day, so a mix does not change under the listener. */
export function dailyShuffle<T>(items: readonly T[], now: number, salt = 0): T[] {
  let seed = (Math.floor(now / DAY) * 2654435761 + salt * 40503) >>> 0;
  const random = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 2 ** 32;
  };
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const other = Math.floor(random() * (index + 1));
    const a = copy[index];
    const b = copy[other];
    if (a !== undefined && b !== undefined) {
      copy[index] = b;
      copy[other] = a;
    }
  }
  return copy;
}

/** Played most in the last 30 days: what the listener has on repeat. */
export function onRepeat(stats: readonly PlayStat[], now: number, limit = 40): Track[] {
  return stats
    .filter((stat) => stat.count >= 2 && now - stat.lastPlayedAt <= 30 * DAY)
    .sort((a, b) => b.count - a.count || b.lastPlayedAt - a.lastPlayedAt)
    .slice(0, limit)
    .map((stat) => stat.track);
}

/** Loved once (played three times or more) but not heard for a month. */
export function throwback(stats: readonly PlayStat[], now: number, limit = 40): Track[] {
  return stats
    .filter((stat) => stat.count >= 3 && now - stat.lastPlayedAt > 30 * DAY)
    .sort((a, b) => b.count - a.count)
    .slice(0, limit)
    .map((stat) => stat.track);
}

/** The listener's most played artists, by plays, with their most played track as the seed. */
export function favouriteArtists(
  stats: readonly PlayStat[],
  limit = 2,
): { name: string; seed: Track; tracks: Track[] }[] {
  const byArtist = new Map<string, { name: string; plays: number; tracks: PlayStat[] }>();
  for (const stat of stats) {
    const lead = creditedArtists(stat.track.artist)[0];
    if (!lead) continue;
    const key = artistKey(lead);
    const entry = byArtist.get(key) ?? { name: lead, plays: 0, tracks: [] };
    entry.plays += stat.count;
    entry.tracks.push(stat);
    byArtist.set(key, entry);
  }
  return [...byArtist.values()]
    .filter((artist) => artist.plays >= 3)
    .sort((a, b) => b.plays - a.plays)
    .slice(0, limit)
    .flatMap((artist) => {
      const ordered = [...artist.tracks].sort((a, b) => b.count - a.count);
      const seed = ordered[0]?.track;
      return seed ? [{ name: artist.name, seed, tracks: ordered.map((stat) => stat.track) }] : [];
    });
}

/** The mixes worth offering, best first. Mixes with too little in them are left out. */
export function mixCards(
  favorites: readonly Track[],
  stats: readonly PlayStat[],
  personalSeeds: readonly Track[],
  now: number,
): MixCard[] {
  const cards: MixCard[] = [];
  if (personalSeeds.length > 0) {
    cards.push({
      id: 'discover',
      kind: 'discover',
      title: 'Mix khám phá',
      subtitle: 'Bài mới hợp gu của bạn',
      tracks: [...personalSeeds],
    });
  }
  const repeat = onRepeat(stats, now);
  if (repeat.length >= 4) {
    cards.push({
      id: 'repeat',
      kind: 'repeat',
      title: 'Nghe lại',
      subtitle: 'Những bài bạn nghe nhiều nhất tháng này',
      tracks: repeat,
    });
  }
  if (favorites.length >= 4) {
    cards.push({
      id: 'favorites',
      kind: 'favorites',
      title: 'Mix yêu thích',
      subtitle: 'Bài bạn yêu thích, xếp lại mỗi ngày',
      tracks: dailyShuffle(favorites, now).slice(0, 60),
    });
  }
  for (const artist of favouriteArtists(stats)) {
    cards.push({
      id: `artist-${encodeURIComponent(artist.name)}`,
      kind: 'artist',
      title: `Mix ${artist.name}`,
      subtitle: `${artist.name} và những nghệ sĩ tương tự`,
      tracks: artist.tracks,
      artist: artist.name,
    });
  }
  const old = throwback(stats, now);
  if (old.length >= 4) {
    cards.push({
      id: 'throwback',
      kind: 'throwback',
      title: 'Hoài niệm',
      subtitle: 'Những bài bạn từng nghe mãi, lâu rồi chưa mở lại',
      tracks: old,
    });
  }
  return cards;
}

export interface WeekStats {
  /** Seconds listened in the last seven days. */
  seconds: number;
  plays: number;
  /** Change against the seven days before, as a fraction; null without a week to compare. */
  change: number | null;
  topArtist: string | null;
  topTrack: Track | null;
  /** Days in a row, ending today or yesterday, with at least one play. */
  streak: number;
}

const startOfDay = (at: number) => {
  const day = new Date(at);
  day.setHours(0, 0, 0, 0);
  return day.getTime();
};

/** A track of unknown length counts as three and a half minutes. */
const lengthOf = (track: Track) => (track.duration && track.duration > 0 ? track.duration : 210);

export function weekStats(plays: readonly { track: Track; at: number }[], now: number): WeekStats {
  const weekStart = now - 7 * DAY;
  const thisWeek = plays.filter((play) => play.at > weekStart && play.at <= now);
  const lastWeek = plays.filter((play) => play.at > weekStart - 7 * DAY && play.at <= weekStart);
  const seconds = thisWeek.reduce((sum, play) => sum + lengthOf(play.track), 0);
  const before = lastWeek.reduce((sum, play) => sum + lengthOf(play.track), 0);

  const artists = new Map<string, { name: string; count: number }>();
  const tracks = new Map<string, { track: Track; count: number }>();
  for (const play of thisWeek) {
    for (const name of creditedArtists(play.track.artist)) {
      const key = artistKey(name);
      const entry = artists.get(key) ?? { name, count: 0 };
      entry.count += 1;
      artists.set(key, entry);
    }
    const entry = tracks.get(play.track.id) ?? { track: play.track, count: 0 };
    entry.count += 1;
    tracks.set(play.track.id, entry);
  }
  const best = <T extends { count: number }>(map: Map<string, T>) =>
    [...map.values()].sort((a, b) => b.count - a.count)[0] ?? null;

  const days = new Set(plays.map((play) => startOfDay(play.at)));
  let streak = 0;
  let day = startOfDay(now);
  if (!days.has(day)) day -= DAY;
  while (days.has(day)) {
    streak += 1;
    // Step back a calendar day; DST makes some days 23 or 25 hours long.
    day = startOfDay(day - DAY / 2);
  }

  return {
    seconds,
    plays: thisWeek.length,
    change: before > 0 ? (seconds - before) / before : null,
    topArtist: best(artists)?.name ?? null,
    topTrack: best(tracks)?.track ?? null,
    streak,
  };
}

/** "Chào buổi sáng" and so on, by the listener's clock. */
export function greeting(now: Date): string {
  const hour = now.getHours();
  if (hour < 5) return 'Khuya rồi';
  if (hour < 11) return 'Chào buổi sáng';
  if (hour < 14) return 'Chào buổi trưa';
  if (hour < 18) return 'Chào buổi chiều';
  return 'Chào buổi tối';
}
