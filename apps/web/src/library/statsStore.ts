/**
 * Listening statistics for this device, kept in localStorage. The arithmetic is
 * in `stats.ts`. Each play also goes to the timed log in `playLog.ts` (Musify Conclude).
 */

import { create } from 'zustand';
import type { Track } from '@/lib/api';
import { clearPlayLog, logPlay } from './playLog';
import { countPlay, sanitizeStats, type PlayStat } from './stats';

const STORAGE_KEY = 'musify.plays.v1';

interface PlayStatsState {
  stats: PlayStat[];
  /** Counts one play. Called by the player once enough of a track has been heard. */
  record: (track: Track) => void;
  clear: () => void;
}

function load(): PlayStat[] {
  try {
    return sanitizeStats(JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null'));
  } catch {
    return []; // storage blocked or corrupt
  }
}

function save(stats: PlayStat[]): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(stats));
  } catch {
    // Storage blocked or full: the numbers last for this session only.
  }
}

export const usePlayStats = create<PlayStatsState>((set, get) => ({
  stats: load(),
  record: (track) => {
    const at = Date.now();
    const stats = countPlay(get().stats, track, at);
    set({ stats });
    save(stats);
    void logPlay(track, at);
  },
  // Clearing the history clears all of it: the counts and the times.
  clear: () => {
    set({ stats: [] });
    save([]);
    void clearPlayLog();
  },
}));
