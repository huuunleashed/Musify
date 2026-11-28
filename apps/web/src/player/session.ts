/**
 * What was playing when the app was last open, so a reload or a new visit
 * picks up at the same track and position (paused — audio never starts on its own).
 */

import type { Track } from '@/lib/api';

export interface SavedSession {
  current: Track;
  queue: Track[];
  /** Seconds into `current`. */
  position: number;
}

export const SESSION_STORAGE_KEY = 'musify.session.v1';
/** Long queues are trimmed around the current track to keep storage small. */
const MAX_SAVED_QUEUE = 200;
/** Resuming a few seconds from the end would just skip to the next track. */
const END_GUARD_SECONDS = 8;

const isTrack = (value: unknown): value is Track => {
  if (typeof value !== 'object' || value === null) return false;
  const track = value as Record<string, unknown>;
  return typeof track.id === 'string' && typeof track.title === 'string';
};

const clean = (track: Track): Track => ({
  id: track.id,
  title: track.title,
  artist: typeof track.artist === 'string' ? track.artist : '',
  thumbnail: typeof track.thumbnail === 'string' ? track.thumbnail : null,
  duration: typeof track.duration === 'number' ? track.duration : null,
});

/** The queue around the current track, capped, with the current track always kept. */
export function trimQueue(queue: readonly Track[], current: Track): Track[] {
  if (queue.length <= MAX_SAVED_QUEUE) return [...queue];
  const index = Math.max(
    0,
    queue.findIndex((track) => track.id === current.id),
  );
  // Keep a little of what was played and most of what is still to come.
  const start = Math.max(0, Math.min(index - 20, queue.length - MAX_SAVED_QUEUE));
  return queue.slice(start, start + MAX_SAVED_QUEUE);
}

export function serializeSession(session: SavedSession): string {
  return JSON.stringify({
    current: clean(session.current),
    queue: trimQueue(session.queue, session.current).map(clean),
    position: Math.max(0, Math.floor(session.position)),
  });
}

/** Rebuilds a session from storage, or null if it is missing or unusable. */
export function parseSession(raw: string | null): SavedSession | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as Record<string, unknown>;
    if (!isTrack(value.current)) return null;
    const current = clean(value.current);
    const queue = (Array.isArray(value.queue) ? value.queue : []).filter(isTrack).map(clean);
    if (!queue.some((track) => track.id === current.id)) queue.unshift(current);

    let position = typeof value.position === 'number' && value.position > 0 ? value.position : 0;
    const length = current.duration ?? 0;
    if (length > 0 && position > length - END_GUARD_SECONDS) position = 0;
    return { current, queue, position };
  } catch {
    return null;
  }
}
