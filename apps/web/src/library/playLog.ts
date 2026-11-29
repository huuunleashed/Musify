/**
 * Every counted play on this device, with its time (IndexedDB `musify-plays`).
 *
 * The statistics in `stats.ts` keep one row per track: enough for "most
 * played", not for "when". Conclude needs the when (time of day, months,
 * streaks), so each play is also written here. Two stores: `plays` holds
 * `{ id, at }` rows, `tracks` the latest name and picture of each track, so the
 * log does not repeat them thousands of times.
 */

import type { Track } from '@/lib/api';
import { storable } from './model';
import { formerDatabasesMoved } from '@/lib/formerNames';

const DB_NAME = 'musify-plays';
const VERSION = 1;
const PLAYS = 'plays';
const TRACKS = 'tracks';
/** About thirty plays a day for nine years; beyond it the oldest go. */
export const PLAY_LOG_LIMIT = 100_000;

export interface LoggedPlay {
  track: Track;
  /** Milliseconds since the epoch. */
  at: number;
}

interface PlayRow {
  id: string;
  at: number;
}

let opening: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  opening ??= formerDatabasesMoved()
    .then(
      () =>
        new Promise<IDBDatabase>((resolve, reject) => {
          const request = window.indexedDB.open(DB_NAME, VERSION);
          request.onupgradeneeded = () => {
            const db = request.result;
            if (!db.objectStoreNames.contains(PLAYS)) {
              db.createObjectStore(PLAYS, { autoIncrement: true }).createIndex('at', 'at');
            }
            if (!db.objectStoreNames.contains(TRACKS))
              db.createObjectStore(TRACKS, { keyPath: 'id' });
          };
          request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => {
              db.close();
              opening = null;
            };
            resolve(db);
          };
          request.onerror = () => reject(request.error ?? new Error('IndexedDB is unavailable'));
          request.onblocked = () => reject(new Error('IndexedDB is blocked by another tab'));
        }),
    )
    .catch((error: unknown) => {
      opening = null;
      throw error;
    });
  return opening;
}

function result<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error('IndexedDB request failed'));
  });
}

function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error('IndexedDB write failed'));
    transaction.onabort = () => reject(transaction.error ?? new Error('IndexedDB write aborted'));
  });
}

function isPlayRow(value: unknown): value is PlayRow {
  if (typeof value !== 'object' || value === null) return false;
  const row = value as Record<string, unknown>;
  return typeof row.id === 'string' && typeof row.at === 'number' && Number.isFinite(row.at);
}

function isTrack(value: unknown): value is Track {
  if (typeof value !== 'object' || value === null) return false;
  const track = value as Record<string, unknown>;
  return typeof track.id === 'string' && typeof track.title === 'string';
}

let writes = 0;

/** Drops the oldest plays once the log is over its limit. */
async function prune(db: IDBDatabase): Promise<void> {
  const transaction = db.transaction(PLAYS, 'readwrite');
  const store = transaction.objectStore(PLAYS);
  const excess = (await result(store.count())) - PLAY_LOG_LIMIT;
  if (excess > 0) {
    let removed = 0;
    const cursor = store.index('at').openCursor();
    cursor.onsuccess = () => {
      const position = cursor.result;
      if (!position || removed >= excess) return;
      position.delete();
      removed += 1;
      position.continue();
    };
  }
  await finished(transaction);
}

/** Writes one play. Failing to is not worth bothering the listener about. */
export async function logPlay(track: Track, at: number): Promise<void> {
  try {
    const db = await open();
    const transaction = db.transaction([PLAYS, TRACKS], 'readwrite');
    transaction.objectStore(PLAYS).add({ id: track.id, at } satisfies PlayRow);
    transaction.objectStore(TRACKS).put(storable(track));
    await finished(transaction);
    writes += 1;
    // Counting on every write would cost more than the check is worth.
    if (writes % 500 === 1) await prune(db);
  } catch {
    // Storage blocked or full: this play is not in Conclude, nothing else changes.
  }
}

/** Plays between `from` and `to` (inclusive, ms), oldest first. All of them without bounds. */
export async function readPlays(from?: number, to?: number): Promise<LoggedPlay[]> {
  const db = await open();
  const transaction = db.transaction([PLAYS, TRACKS]);
  const range =
    from !== undefined && to !== undefined
      ? IDBKeyRange.bound(from, to)
      : from !== undefined
        ? IDBKeyRange.lowerBound(from)
        : to !== undefined
          ? IDBKeyRange.upperBound(to)
          : undefined;
  const [rows, tracks] = await Promise.all([
    result<unknown[]>(transaction.objectStore(PLAYS).index('at').getAll(range)),
    result<unknown[]>(transaction.objectStore(TRACKS).getAll()),
  ]);
  const byId = new Map<string, Track>();
  for (const track of tracks) if (isTrack(track)) byId.set(track.id, track);
  const plays: LoggedPlay[] = [];
  for (const row of rows) {
    if (!isPlayRow(row)) continue;
    const track = byId.get(row.id);
    if (track) plays.push({ track, at: row.at });
  }
  return plays;
}

/** When the first play still in the log was heard, or null when there is none. */
export async function firstLoggedAt(): Promise<number | null> {
  const db = await open();
  const cursor = await result(db.transaction(PLAYS).objectStore(PLAYS).index('at').openCursor());
  const value: unknown = cursor?.value;
  return isPlayRow(value) ? value.at : null;
}

export async function clearPlayLog(): Promise<void> {
  try {
    const db = await open();
    const transaction = db.transaction([PLAYS, TRACKS], 'readwrite');
    transaction.objectStore(PLAYS).clear();
    transaction.objectStore(TRACKS).clear();
    await finished(transaction);
  } catch {
    // Nothing stored, or storage blocked: there is nothing to clear.
  }
}
