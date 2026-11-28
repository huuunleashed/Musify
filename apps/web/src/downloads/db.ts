/**
 * Offline audio on this device (IndexedDB).
 *
 * Two object stores keyed by track id: `tracks` holds what the lists show,
 * `audio` holds the bytes. Listing downloads therefore never loads megabytes of
 * audio into memory.
 */

import type { SavedTrack } from './model';
import { parseSaved } from './model';
import { formerDatabasesMoved } from '@/lib/formerNames';

const DB_NAME = 'musify-downloads';
const VERSION = 1;
const TRACKS = 'tracks';
const AUDIO = 'audio';

let opening: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  opening ??= formerDatabasesMoved()
    .then(
      () =>
        new Promise<IDBDatabase>((resolve, reject) => {
          const request = window.indexedDB.open(DB_NAME, VERSION);
          request.onupgradeneeded = () => {
            const db = request.result;
            if (!db.objectStoreNames.contains(TRACKS))
              db.createObjectStore(TRACKS, { keyPath: 'id' });
            if (!db.objectStoreNames.contains(AUDIO)) db.createObjectStore(AUDIO);
          };
          request.onsuccess = () => {
            const db = request.result;
            // Another tab upgrading the schema must not be blocked by this one.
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
      // Let a later call try again rather than caching the failure.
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
    // A full disk aborts the transaction; the error says so (QuotaExceededError).
    transaction.onabort = () => reject(transaction.error ?? new Error('IndexedDB write aborted'));
  });
}

/** Everything saved, newest first. Rows that no longer make sense are skipped. */
export async function listSaved(): Promise<SavedTrack[]> {
  const db = await open();
  const rows = await result<unknown[]>(db.transaction(TRACKS).objectStore(TRACKS).getAll());
  return rows
    .map(parseSaved)
    .filter((row): row is SavedTrack => row !== null)
    .sort((a, b) => b.savedAt - a.savedAt);
}

/** Writes the listing row and the audio together: a download is either whole or absent. */
export async function saveTrack(saved: SavedTrack, audio: Blob): Promise<void> {
  const db = await open();
  const transaction = db.transaction([TRACKS, AUDIO], 'readwrite');
  transaction.objectStore(TRACKS).put(saved);
  transaction.objectStore(AUDIO).put(audio, saved.id);
  await finished(transaction);
}

export async function readAudio(id: string): Promise<Blob | null> {
  const db = await open();
  const blob = await result<unknown>(db.transaction(AUDIO).objectStore(AUDIO).get(id));
  return blob instanceof Blob ? blob : null;
}

export async function removeTrack(id: string): Promise<void> {
  const db = await open();
  const transaction = db.transaction([TRACKS, AUDIO], 'readwrite');
  transaction.objectStore(TRACKS).delete(id);
  transaction.objectStore(AUDIO).delete(id);
  await finished(transaction);
}

export async function removeAll(): Promise<void> {
  const db = await open();
  const transaction = db.transaction([TRACKS, AUDIO], 'readwrite');
  transaction.objectStore(TRACKS).clear();
  transaction.objectStore(AUDIO).clear();
  await finished(transaction);
}
