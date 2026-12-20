/** Pure queue operations. The store applies them; nothing here touches audio. */

import type { Track } from '@/lib/api';

export type RepeatMode = 'off' | 'all' | 'one';

/** Keep an unavailable queue from looping. Never advance past an account
 * gate, network outage, rate limit, or the listener's explicit stop. */
export function canSkipFailure(status: number, skipped: number, repeat: RepeatMode): boolean {
  return skipped < 3 && repeat !== 'one' && [400, 404, 410, 503].includes(status);
}

const indexOfTrack = (queue: readonly Track[], id: string | undefined) =>
  id === undefined ? -1 : queue.findIndex((track) => track.id === id);

/** Tracks after the current one, in play order. */
export function upcoming(queue: readonly Track[], current: Track | null): Track[] {
  const index = indexOfTrack(queue, current?.id);
  return index === -1 ? [] : queue.slice(index + 1);
}

/** What plays when the current track ends or the listener skips forward. */
export function trackAfter(
  queue: readonly Track[],
  current: Track | null,
  repeat: RepeatMode,
): Track | null {
  const index = indexOfTrack(queue, current?.id);
  if (index === -1) return null;
  return queue[index + 1] ?? (repeat === 'all' ? (queue[0] ?? null) : null);
}

/**
 * How long a track has played when the one after it is fetched ahead. Someone
 * skipping through a list moves on sooner; past this they usually listen on,
 * and the server then has minutes, not seconds, to get the next one ready.
 */
export const WARM_AFTER_SECONDS = 10;
/** How close to its end a short track is when the one after it is fetched. */
export const WARM_AHEAD_SECONDS = 30;

/**
 * The track worth fetching ahead of its turn: the one that follows, once the
 * current track has played a little or is nearly over. Nothing while a single
 * track is on repeat.
 */
export function trackToWarm(
  queue: readonly Track[],
  current: Track | null,
  repeat: RepeatMode,
  position: number,
  duration: number,
): Track | null {
  if (repeat === 'one') return null;
  const nearlyOver =
    Number.isFinite(duration) && duration > 0 && duration - position <= WARM_AHEAD_SECONDS;
  if (position < WARM_AFTER_SECONDS && !nearlyOver) return null;
  const next = trackAfter(queue, current, repeat);
  return next && next.id !== current?.id ? next : null;
}

export function trackBefore(queue: readonly Track[], current: Track | null): Track | null {
  const index = indexOfTrack(queue, current?.id);
  return index > 0 ? (queue[index - 1] ?? null) : null;
}

/** Puts `track` right after the current one, moving it if it was already queued. */
export function insertNext(queue: readonly Track[], current: Track | null, track: Track): Track[] {
  if (track.id === current?.id) return [...queue];
  const without = queue.filter((item) => item.id !== track.id);
  const index = indexOfTrack(without, current?.id);
  return [...without.slice(0, index + 1), track, ...without.slice(index + 1)];
}

/** Adds `track` to the end unless it is already waiting. */
export function append(queue: readonly Track[], track: Track): Track[] {
  return queue.some((item) => item.id === track.id) ? [...queue] : [...queue, track];
}

/** Removes a waiting track. The current track is never removed. */
export function remove(queue: readonly Track[], current: Track | null, id: string): Track[] {
  return id === current?.id ? [...queue] : queue.filter((track) => track.id !== id);
}

/**
 * Shuffles everything after the current track (Fisher–Yates), leaving what has
 * already played in place. `random` is injectable so tests are deterministic.
 */
export function shuffleUpcoming(
  queue: readonly Track[],
  current: Track | null,
  random: () => number = Math.random,
): Track[] {
  const index = indexOfTrack(queue, current?.id);
  const head = queue.slice(0, index + 1);
  const tail = queue.slice(index + 1);
  for (let i = tail.length - 1; i > 0; i -= 1) {
    const j = Math.floor(random() * (i + 1));
    const a = tail[i];
    const b = tail[j];
    if (a && b) {
      tail[i] = b;
      tail[j] = a;
    }
  }
  return [...head, ...tail];
}

/**
 * Undoes a shuffle: tracks after the current one return to the order they had
 * in `original`. Tracks added while shuffled keep their place at the end.
 */
export function restoreOrder(
  queue: readonly Track[],
  current: Track | null,
  original: readonly Track[],
): Track[] {
  const index = indexOfTrack(queue, current?.id);
  const head = queue.slice(0, index + 1);
  const tail = queue.slice(index + 1);
  const rank = new Map(original.map((track, position) => [track.id, position]));
  const known = tail.filter((track) => rank.has(track.id));
  const added = tail.filter((track) => !rank.has(track.id));
  known.sort((a, b) => (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0));
  return [...head, ...known, ...added];
}

/**
 * Puts the waiting tracks named in `order` into that order. Waiting tracks it
 * does not name keep their own order, after the named ones. What has played,
 * and the current track, stay where they are.
 */
export function reorderUpcoming(
  queue: readonly Track[],
  current: Track | null,
  order: readonly string[],
): Track[] {
  const index = indexOfTrack(queue, current?.id);
  const head = queue.slice(0, index + 1);
  const tail = queue.slice(index + 1);
  const rank = new Map(order.map((id, position) => [id, position]));
  const named = tail.filter((track) => rank.has(track.id));
  const unnamed = tail.filter((track) => !rank.has(track.id));
  named.sort((a, b) => (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0));
  return [...head, ...named, ...unnamed];
}

/**
 * Moves a waiting track one place earlier (-1) or later (+1). At either end of
 * the waiting tracks nothing changes: it never jumps ahead of the current track.
 */
export function moveUpcoming(
  queue: readonly Track[],
  current: Track | null,
  id: string,
  step: -1 | 1,
): Track[] {
  const index = indexOfTrack(queue, current?.id);
  const from = indexOfTrack(queue, id);
  const to = from + step;
  const next = [...queue];
  if (from <= index || to <= index || to >= queue.length) return next;
  const [moved] = next.splice(from, 1);
  if (moved) next.splice(to, 0, moved);
  return next;
}
