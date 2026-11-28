/** What a download is, and the small decisions around it. No storage, no network. */

import type { Lyrics, Track } from '@/lib/api';

export interface SavedTrack {
  id: string;
  track: Track;
  /** Bytes of audio on the device. */
  size: number;
  mime: string;
  savedAt: number;
  /** Lyrics kept for offline: null when the track has none, undefined when not fetched. */
  lyrics?: Lyrics | null;
}

/** A download in flight. */
export interface Transfer {
  track: Track;
  received: number;
  /** Null when the server streams without saying how much is coming. */
  total: number | null;
}

/** At most this many tracks are fetched at once; the rest wait their turn. */
export const CONCURRENT_DOWNLOADS = 2;

/** Only what a list needs is kept: chart ranks and labels do not belong to a saved track. */
export function slimTrack(track: Track): Track {
  return {
    id: track.id,
    title: track.title,
    artist: track.artist,
    thumbnail: track.thumbnail,
    duration: track.duration,
  };
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null;

function parseLyrics(raw: unknown): Lyrics | null | undefined {
  if (raw === null) return null;
  if (!isObject(raw)) return undefined;
  return {
    synced: typeof raw.synced === 'string' ? raw.synced : null,
    plain: typeof raw.plain === 'string' ? raw.plain : null,
    instrumental: raw.instrumental === true,
  };
}

/** A row read back from storage, checked before it is trusted. */
export function parseSaved(raw: unknown): SavedTrack | null {
  if (!isObject(raw) || typeof raw.id !== 'string' || !isObject(raw.track)) return null;
  const { track } = raw;
  if (track.id !== raw.id || typeof track.title !== 'string' || typeof track.artist !== 'string') {
    return null;
  }
  return {
    id: raw.id,
    track: {
      id: raw.id,
      title: track.title,
      artist: track.artist,
      thumbnail: typeof track.thumbnail === 'string' ? track.thumbnail : null,
      duration: typeof track.duration === 'number' ? track.duration : null,
    },
    size: typeof raw.size === 'number' && raw.size > 0 ? raw.size : 0,
    mime: typeof raw.mime === 'string' ? raw.mime : 'audio/mp4',
    savedAt: typeof raw.savedAt === 'number' ? raw.savedAt : 0,
    lyrics: parseLyrics(raw.lyrics),
  };
}

const ONE_DECIMAL = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
const TWO_DECIMALS = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 2 });

/** "850 KB", "15,8 MB", "1,25 GB". */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  const megabytes = bytes / (1024 * 1024);
  if (megabytes < 1) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  if (megabytes < 1024) return `${ONE_DECIMAL.format(megabytes)} MB`;
  return `${TWO_DECIMALS.format(megabytes / 1024)} GB`;
}

/** 0–1, or null when the size of the download is not known. */
export function fraction(transfer: Pick<Transfer, 'received' | 'total'>): number | null {
  if (transfer.total === null || transfer.total <= 0) return null;
  return Math.min(1, transfer.received / transfer.total);
}

/**
 * "42%", or how much has arrived when there is no total to compare with. Empty
 * until the first byte: the server may still be fetching the track itself.
 */
export function progressLabel(transfer: Pick<Transfer, 'received' | 'total'>): string {
  const done = fraction(transfer);
  if (done !== null) return `${Math.floor(done * 100)}%`;
  return transfer.received > 0 ? formatBytes(transfer.received) : '';
}

/** The tracks to start now, given how many are already running. */
export function nextToStart<T>(waiting: readonly T[], running: number): T[] {
  return waiting.slice(0, Math.max(0, CONCURRENT_DOWNLOADS - running));
}

/** Tracks worth queueing from a list: not saved, not in flight, not waiting, no repeats. */
export function toQueue(tracks: readonly Track[], taken: (id: string) => boolean): Track[] {
  const seen = new Set<string>();
  const fresh: Track[] = [];
  for (const track of tracks) {
    if (seen.has(track.id) || taken(track.id)) continue;
    seen.add(track.id);
    fresh.push(track);
  }
  return fresh;
}

/** Whether a failed write was the device running out of room. */
export function isOutOfSpace(error: unknown): boolean {
  return error instanceof DOMException && error.name === 'QuotaExceededError';
}
