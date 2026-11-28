/**
 * Musify was called Aurora until its public release. Browsers that ran it then keep
 * the library, settings and saved data under the old names; this moves them once,
 * before anything reads them. Delete this module once no such browser is left.
 */

const OLD_PREFIX = 'aurora.';
const NEW_PREFIX = 'musify.';

const DATABASES: ReadonlyArray<readonly [from: string, to: string]> = [
  ['aurora-downloads', 'musify-downloads'],
  ['aurora-plays', 'musify-plays'],
  ['aurora-wallpaper', 'musify-wallpaper'],
];

/** Service worker caches under the old names; the new ones fill again on their own. */
const OLD_CACHES = ['aurora-artwork', 'aurora-wallpapers'];

/** Library files exported before the rename carry this format name. */
export const FORMER_LIBRARY_FORMAT = 'aurora-library';

/** Old keys and where they go. A key whose new name is already taken stays put. */
export function keysToMove(keys: readonly string[]): Array<[from: string, to: string]> {
  const present = new Set(keys);
  return keys
    .filter((key) => key.startsWith(OLD_PREFIX))
    .map((key): [string, string] => [key, NEW_PREFIX + key.slice(OLD_PREFIX.length)])
    .filter(([, to]) => !present.has(to));
}

export function moveStoredKeys(storage: Storage): void {
  const keys = Array.from({ length: storage.length }, (_, index) => storage.key(index)).filter(
    (key): key is string => key !== null,
  );
  for (const [from, to] of keysToMove(keys)) {
    const value = storage.getItem(from);
    if (value === null) continue;
    storage.setItem(to, value);
    storage.removeItem(from);
  }
}

/** Which databases to copy: the old one exists and the new one does not yet. */
export function databasesToMove(existing: readonly string[]): Array<readonly [string, string]> {
  const present = new Set(existing);
  return DATABASES.filter(([from, to]) => present.has(from) && !present.has(to));
}

let moving: Promise<void> | null = null;

/**
 * Resolves once old databases are copied to their new names. Every database module
 * waits for it before opening its own, so nothing creates an empty new database
 * first. A failure leaves the old data where it was and lets the app carry on.
 */
export function formerDatabasesMoved(): Promise<void> {
  moving ??= moveDatabases().catch(() => undefined);
  return moving;
}

async function moveDatabases(): Promise<void> {
  if (typeof window === 'undefined' || !('indexedDB' in window)) return;
  if ('caches' in window) {
    await Promise.all(OLD_CACHES.map((name) => window.caches.delete(name))).catch(() => undefined);
  }
  // Without a list there is no way to tell an old database from a missing one.
  if (typeof window.indexedDB.databases !== 'function') return;
  const existing = (await window.indexedDB.databases())
    .map((info) => info.name)
    .filter((name): name is string => typeof name === 'string');
  for (const [from, to] of databasesToMove(existing)) {
    try {
      await copyDatabase(from, to);
    } catch {
      // Drop the half-made copy so the next load tries again; the old data stays.
      window.indexedDB.deleteDatabase(to);
      continue;
    }
    // Not awaited: a tab still running the old app holds the database open and
    // would keep this waiting, and with it every database in this one.
    window.indexedDB.deleteDatabase(from);
  }
}

interface StoreCopy {
  name: string;
  keyPath: string | string[] | null;
  autoIncrement: boolean;
  indexes: Array<{
    name: string;
    keyPath: string | string[];
    unique: boolean;
    multiEntry: boolean;
  }>;
  keys: IDBValidKey[];
  values: unknown[];
}

async function copyDatabase(from: string, to: string): Promise<void> {
  const source = await settle(window.indexedDB.open(from));
  const version = source.version;
  let stores: StoreCopy[];
  try {
    stores = await readStores(source);
  } finally {
    source.close();
  }

  const request = window.indexedDB.open(to, version);
  request.onupgradeneeded = () => {
    for (const store of stores) {
      const created = request.result.createObjectStore(store.name, {
        keyPath: store.keyPath,
        autoIncrement: store.autoIncrement,
      });
      for (const index of store.indexes) {
        created.createIndex(index.name, index.keyPath, {
          unique: index.unique,
          multiEntry: index.multiEntry,
        });
      }
    }
  };
  const target = await settle(request);
  try {
    if (stores.length === 0) return;
    const names = stores.map((store) => store.name);
    const transaction = target.transaction(names, 'readwrite');
    for (const store of stores) {
      const destination = transaction.objectStore(store.name);
      store.values.forEach((value, index) => {
        // A store with a key path takes the key from the value and refuses a second one.
        if (store.keyPath === null) destination.put(value, store.keys[index]);
        else destination.put(value);
      });
    }
    await done(transaction);
  } finally {
    target.close();
  }
}

async function readStores(db: IDBDatabase): Promise<StoreCopy[]> {
  const names = Array.from(db.objectStoreNames);
  if (names.length === 0) return [];
  const transaction = db.transaction(names, 'readonly');
  const reads = names.map(async (name): Promise<StoreCopy> => {
    const store = transaction.objectStore(name);
    const [keys, values] = await Promise.all([settle(store.getAllKeys()), settle(store.getAll())]);
    return {
      name,
      keyPath: store.keyPath,
      autoIncrement: store.autoIncrement,
      indexes: Array.from(store.indexNames, (indexName) => {
        const index = store.index(indexName);
        return {
          name: indexName,
          keyPath: index.keyPath,
          unique: index.unique,
          multiEntry: index.multiEntry,
        };
      }),
      keys,
      values,
    };
  });
  return Promise.all(reads);
}

function settle<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error('IndexedDB request failed'));
  });
}

function done(transaction: IDBTransaction): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error('IndexedDB write failed'));
    transaction.onabort = () => reject(transaction.error ?? new Error('IndexedDB write aborted'));
  });
}
