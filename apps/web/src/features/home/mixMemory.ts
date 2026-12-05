/**
 * The mixes fetched today, kept on this device. A mix is made for the day:
 * playing from it, coming back to it or reloading the page must not remake it
 * (it used to be remade each time a play changed the listener's taste).
 */

import type { Track } from '@/lib/api';

const STORAGE_KEY = 'musify.mixes.v1';

const isTrack = (value: unknown): value is Track =>
  typeof value === 'object' &&
  value !== null &&
  typeof (value as { id?: unknown }).id === 'string' &&
  typeof (value as { title?: unknown }).title === 'string';

/** Today's mixes from what was stored; anything from another day, or damaged, is dropped. */
export function parseKept(raw: string | null, day: number): Record<string, Track[]> {
  try {
    const stored = JSON.parse(raw ?? 'null') as { day?: unknown; mixes?: unknown } | null;
    if (!stored || stored.day !== day || typeof stored.mixes !== 'object' || !stored.mixes) {
      return {};
    }
    const mixes: Record<string, Track[]> = {};
    for (const [id, tracks] of Object.entries(stored.mixes)) {
      if (Array.isArray(tracks) && tracks.length > 0 && tracks.every(isTrack)) mixes[id] = tracks;
    }
    return mixes;
  } catch {
    return {};
  }
}

const read = (day: number) => {
  try {
    return parseKept(window.localStorage.getItem(STORAGE_KEY), day);
  } catch {
    return {};
  }
};

export function keptMix(id: string, day: number): Track[] | null {
  return read(day)[id] ?? null;
}

export function keepMix(id: string, day: number, tracks: readonly Track[]): void {
  if (tracks.length === 0) return;
  try {
    const mixes = { ...read(day), [id]: [...tracks] };
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify({ day, mixes }));
  } catch {
    // Storage full or blocked: the mix lasts as long as the page.
  }
}
