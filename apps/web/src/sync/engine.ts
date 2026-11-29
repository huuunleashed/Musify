/**
 * Keeps the library and settings in step with the account.
 *
 * Each document has a revision on the server. This device remembers the
 * revision it last saw and the content it agreed on then (the *base*). A sync
 * fetches the account's copy, merges it three ways with what is here
 * (`merge.ts`), shows the result here and sends it back, naming the revision
 * it started from; if another device wrote in between, the server says so
 * (`409`) and the round starts again with the newer copy.
 *
 * A device whose library came from another account (one shared computer) does
 * not pour that library into the new account: the new account's copy replaces
 * it. A device that never synced adds its library to the first account it
 * signs in to.
 */

import { create } from 'zustand';
import { api, ApiError } from '@/lib/api';
import { isSame } from './merge';
import { libraryDoc, settingsDoc, type DocKind, type SyncDoc } from './docs';

const STORAGE_KEY = 'musify.sync.v1';
const JSON_BODY = { 'Content-Type': 'application/json' };
const PUSH_AFTER_MS = 2000;
const PULL_EVERY_MS = 5 * 60 * 1000;
/** Coming back to the app asks again, but not more often than this. */
const PULL_ON_RETURN_AFTER_MS = 30 * 1000;

export type SyncState = 'off' | 'syncing' | 'synced' | 'offline' | 'error';

interface SyncStatus {
  state: SyncState;
  lastSyncedAt: number | null;
  message: string | null;
}

export const useSyncStatus = create<SyncStatus>(() => ({
  state: 'off',
  lastSyncedAt: null,
  message: null,
}));

interface Kept {
  revision: number;
  /** Null when it did not fit in storage: the next sync then keeps both sides. */
  base: unknown;
}

interface Record {
  userId: string;
  docs: Partial<{ [kind in DocKind]: Kept }>;
}

function loadRecord(): Record | null {
  try {
    const value = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null') as Record | null;
    return value && typeof value.userId === 'string' && typeof value.docs === 'object'
      ? value
      : null;
  } catch {
    return null;
  }
}

function saveRecord(record: Record): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(record));
  } catch {
    // Full: keep the revisions without the bases rather than nothing.
    const slim: Record = { userId: record.userId, docs: {} };
    for (const [kind, kept] of Object.entries(record.docs) as [DocKind, Kept][]) {
      slim.docs[kind] = { revision: kept.revision, base: null };
    }
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(slim));
    } catch {
      // Storage blocked: every sync merges as a first one, which loses nothing.
    }
  }
}

interface Answer {
  revision?: unknown;
  data?: unknown;
  unchanged?: unknown;
}

type Mode = 'merge' | 'replace';

/** Suppresses the change listeners while a merged result is written into the stores. */
let applying = false;

async function syncDoc<T>(doc: SyncDoc<T>, userId: string, mode: Mode): Promise<void> {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const record = loadRecord();
    const kept = record?.userId === userId ? record.docs[doc.kind] : undefined;
    const base = kept?.base === null || kept === undefined ? null : doc.parse(kept.base);
    const since = base !== null && kept ? `?since=${kept.revision}` : '';
    const answer = await api<Answer>(`/me/sync/${doc.kind}${since}`);
    const revision = typeof answer.revision === 'number' ? answer.revision : 0;
    const remote =
      answer.unchanged === true ? base : answer.data == null ? null : doc.parse(answer.data);

    const local = doc.read();
    let merged: T;
    if (mode === 'replace') merged = remote ?? doc.empty;
    else if (remote === null) merged = local;
    else if (kept && revision === kept.revision) merged = local;
    else merged = doc.merge(base, local, remote);

    if (!isSame(merged, local)) {
      applying = true;
      try {
        doc.apply(merged);
      } finally {
        applying = false;
      }
    }

    // Written only after a round succeeds, so a reload midway starts it again.
    const remember = (nextRevision: number) => {
      const current = loadRecord();
      const next: Record = current?.userId === userId ? current : { userId, docs: {} };
      next.docs[doc.kind] = { revision: nextRevision, base: merged };
      saveRecord(next);
    };

    if (
      (remote !== null && isSame(merged, remote)) ||
      (remote === null && isSame(merged, doc.empty))
    ) {
      remember(revision);
      return;
    }
    try {
      const written = await api<{ revision?: unknown }>(`/me/sync/${doc.kind}`, {
        method: 'PUT',
        headers: JSON_BODY,
        body: JSON.stringify({ baseRevision: revision, data: merged }),
      });
      remember(typeof written.revision === 'number' ? written.revision : revision + 1);
      return;
    } catch (failure) {
      // Another device wrote first: merge with theirs and try again.
      if (failure instanceof ApiError && failure.status === 409) continue;
      throw failure;
    }
  }
  throw new Error('Không đồng bộ được: dữ liệu đổi liên tục trên thiết bị khác.');
}

/** A document with its content type erased, so both can be handled in one list. */
interface Runner {
  kind: DocKind;
  sync: (userId: string, mode: Mode) => Promise<void>;
  subscribe: (onChange: () => void) => () => void;
}

const runner = <T>(doc: SyncDoc<T>): Runner => ({
  kind: doc.kind,
  sync: (userId, mode) => syncDoc(doc, userId, mode),
  subscribe: doc.subscribe,
});

const DOCS: readonly Runner[] = [runner(libraryDoc), runner(settingsDoc)];

export interface SyncSession {
  /** Sends whatever is waiting. */
  flush: () => Promise<void>;
  stop: () => void;
}

/** Starts keeping this device in step with `userId`'s account. */
export function startSync(userId: string): SyncSession {
  const record = loadRecord();
  // Someone else's library is on this device: until each document has synced
  // once, the account's copy replaces what is here instead of merging with it.
  const replacing = new Set<DocKind>(
    record && record.userId !== userId ? DOCS.map((doc) => doc.kind) : [],
  );

  let stopped = false;
  const chains = new Map<DocKind, Promise<void>>();
  const timers = new Map<DocKind, number>();
  let lastPull = 0;

  const run = (doc: Runner) => {
    const previous = chains.get(doc.kind) ?? Promise.resolve();
    const next = previous
      .catch(() => undefined)
      .then(async () => {
        if (stopped) return;
        useSyncStatus.setState({ state: 'syncing' });
        try {
          await doc.sync(userId, replacing.has(doc.kind) ? 'replace' : 'merge');
          replacing.delete(doc.kind);
          useSyncStatus.setState({ state: 'synced', lastSyncedAt: Date.now(), message: null });
        } catch (failure) {
          const offline = failure instanceof ApiError && failure.status === 0;
          useSyncStatus.setState({
            state: offline ? 'offline' : 'error',
            message: failure instanceof Error ? failure.message : null,
          });
        }
      });
    chains.set(doc.kind, next);
    return next;
  };

  const all = async () => {
    lastPull = Date.now();
    await Promise.all(DOCS.map(run));
  };

  const schedule = (doc: Runner) => {
    if (applying || stopped) return;
    window.clearTimeout(timers.get(doc.kind));
    timers.set(
      doc.kind,
      window.setTimeout(() => {
        timers.delete(doc.kind);
        void run(doc);
      }, PUSH_AFTER_MS),
    );
  };

  const unsubscribes = DOCS.map((doc) => doc.subscribe(() => schedule(doc)));

  const onReturn = () => {
    if (document.visibilityState === 'visible' && Date.now() - lastPull > PULL_ON_RETURN_AFTER_MS) {
      void all();
    }
  };
  const onOnline = () => void all();
  document.addEventListener('visibilitychange', onReturn);
  window.addEventListener('focus', onReturn);
  window.addEventListener('online', onOnline);
  const poll = window.setInterval(() => {
    if (document.visibilityState === 'visible') void all();
  }, PULL_EVERY_MS);

  void all();

  return {
    flush: async () => {
      const waiting = DOCS.filter((doc) => timers.has(doc.kind));
      for (const doc of waiting) window.clearTimeout(timers.get(doc.kind));
      timers.clear();
      await Promise.all([...waiting.map(run), ...chains.values()]);
    },
    stop: () => {
      stopped = true;
      for (const unsubscribe of unsubscribes) unsubscribe();
      for (const timer of timers.values()) window.clearTimeout(timer);
      timers.clear();
      window.clearInterval(poll);
      document.removeEventListener('visibilitychange', onReturn);
      window.removeEventListener('focus', onReturn);
      window.removeEventListener('online', onOnline);
      useSyncStatus.setState({ state: 'off', message: null });
    },
  };
}
