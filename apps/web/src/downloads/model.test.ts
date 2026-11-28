import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  CONCURRENT_DOWNLOADS,
  formatBytes,
  fraction,
  isOutOfSpace,
  nextToStart,
  parseSaved,
  progressLabel,
  slimTrack,
  toQueue,
} from './model';

const track = (id: string): Track => ({
  id,
  title: `T ${id}`,
  artist: 'A',
  thumbnail: null,
  duration: 200,
});

describe('formatBytes', () => {
  it('picks a unit a person would', () => {
    expect(formatBytes(0)).toBe('0 MB');
    expect(formatBytes(300)).toBe('1 KB');
    expect(formatBytes(870 * 1024)).toBe('870 KB');
    expect(formatBytes(15_753_603)).toBe('15 MB');
    expect(formatBytes(3.26 * 1024 * 1024)).toBe('3,3 MB');
    expect(formatBytes(1.5 * 1024 ** 3)).toBe('1,5 GB');
  });

  it('does not print nonsense', () => {
    expect(formatBytes(Number.NaN)).toBe('0 MB');
    expect(formatBytes(-5)).toBe('0 MB');
  });
});

describe('progress', () => {
  it('is a share of the total when the server gave one', () => {
    expect(fraction({ received: 250, total: 1000 })).toBe(0.25);
    expect(progressLabel({ received: 429, total: 1000 })).toBe('42%');
  });

  it('never claims more than everything', () => {
    expect(fraction({ received: 1200, total: 1000 })).toBe(1);
  });

  it('falls back to what has arrived when the total is unknown', () => {
    expect(fraction({ received: 2 * 1024 * 1024, total: null })).toBeNull();
    expect(progressLabel({ received: 2 * 1024 * 1024, total: null })).toBe('2 MB');
  });

  it('says nothing before anything has arrived', () => {
    expect(progressLabel({ received: 0, total: null })).toBe('');
    expect(progressLabel({ received: 0, total: 1000 })).toBe('0%');
  });
});

describe('queueing', () => {
  it('starts only as many as there are free slots', () => {
    const waiting = ['a', 'b', 'c'];
    expect(nextToStart(waiting, 0)).toEqual(['a', 'b']);
    expect(nextToStart(waiting, CONCURRENT_DOWNLOADS - 1)).toEqual(['a']);
    expect(nextToStart(waiting, CONCURRENT_DOWNLOADS)).toEqual([]);
    expect(nextToStart(waiting, 9)).toEqual([]);
  });

  it('skips what is already taken care of, and repeats within the list', () => {
    const taken = new Set(['b']);
    const fresh = toQueue([track('a'), track('b'), track('a'), track('c')], (id) => taken.has(id));
    expect(fresh.map((item) => item.id)).toEqual(['a', 'c']);
  });
});

describe('slimTrack', () => {
  it('drops what only a chart row carries', () => {
    expect(slimTrack({ ...track('a'), rank: 3, durationLabel: '3:20' })).toEqual(track('a'));
  });
});

describe('parseSaved', () => {
  const row = { id: 'a', track: track('a'), size: 3_000_000, mime: 'audio/mp4', savedAt: 5 };

  it('reads a row back as it was written', () => {
    expect(parseSaved({ ...row, lyrics: null })).toEqual({ ...row, lyrics: null });
    expect(parseSaved(row)).toEqual({ ...row, lyrics: undefined });
  });

  it('keeps saved lyrics', () => {
    const saved = parseSaved({
      ...row,
      lyrics: { synced: '[00:01.00] a', plain: 'a', instrumental: false },
    });
    expect(saved?.lyrics).toEqual({ synced: '[00:01.00] a', plain: 'a', instrumental: false });
  });

  it('refuses rows that do not describe a track', () => {
    expect(parseSaved(null)).toBeNull();
    expect(parseSaved({ id: 'a' })).toBeNull();
    expect(parseSaved({ ...row, track: { ...track('b') } })).toBeNull();
    expect(parseSaved({ ...row, track: { id: 'a', title: 5, artist: 'A' } })).toBeNull();
  });

  it('repairs fields that are not essential', () => {
    expect(parseSaved({ id: 'a', track: { id: 'a', title: 'T', artist: 'A' } })).toEqual({
      id: 'a',
      track: { id: 'a', title: 'T', artist: 'A', thumbnail: null, duration: null },
      size: 0,
      mime: 'audio/mp4',
      savedAt: 0,
      lyrics: undefined,
    });
  });
});

describe('isOutOfSpace', () => {
  it('recognises a full disk and nothing else', () => {
    expect(isOutOfSpace(new DOMException('full', 'QuotaExceededError'))).toBe(true);
    expect(isOutOfSpace(new DOMException('gone', 'AbortError'))).toBe(false);
    expect(isOutOfSpace(new Error('QuotaExceededError'))).toBe(false);
  });
});
