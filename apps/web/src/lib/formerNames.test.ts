import { describe, expect, it } from 'vitest';
import { databasesToMove, keysToMove, moveStoredKeys } from './formerNames';

class MemoryStorage implements Storage {
  private items = new Map<string, string>();
  get length(): number {
    return this.items.size;
  }
  clear(): void {
    this.items.clear();
  }
  getItem(key: string): string | null {
    return this.items.get(key) ?? null;
  }
  key(index: number): string | null {
    return [...this.items.keys()][index] ?? null;
  }
  removeItem(key: string): void {
    this.items.delete(key);
  }
  setItem(key: string, value: string): void {
    this.items.set(key, value);
  }
}

describe('keysToMove', () => {
  it('renames old keys and leaves everything else alone', () => {
    expect(keysToMove(['aurora.library.v1', 'aurora.glass', 'other', 'auroral'])).toEqual([
      ['aurora.library.v1', 'musify.library.v1'],
      ['aurora.glass', 'musify.glass'],
    ]);
  });

  it('never overwrites a key the new name already has', () => {
    expect(keysToMove(['aurora.theme.v1', 'musify.theme.v1'])).toEqual([]);
  });
});

describe('moveStoredKeys', () => {
  it('moves the values and removes the old keys', () => {
    const storage = new MemoryStorage();
    storage.setItem('aurora.library.v1', '{"favorites":[]}');
    storage.setItem('aurora.theme.v1', 'old');
    storage.setItem('musify.theme.v1', 'new');
    moveStoredKeys(storage);
    expect(storage.getItem('musify.library.v1')).toBe('{"favorites":[]}');
    expect(storage.getItem('aurora.library.v1')).toBeNull();
    expect(storage.getItem('musify.theme.v1')).toBe('new');
    expect(storage.getItem('aurora.theme.v1')).toBe('old');
  });
});

describe('databasesToMove', () => {
  it('copies an old database only when the new one does not exist yet', () => {
    expect(databasesToMove(['aurora-plays', 'aurora-wallpaper', 'musify-wallpaper'])).toEqual([
      ['aurora-plays', 'musify-plays'],
    ]);
    expect(databasesToMove(['something-else'])).toEqual([]);
  });
});
