import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  append,
  canSkipFailure,
  insertNext,
  moveUpcoming,
  remove,
  reorderUpcoming,
  restoreOrder,
  shuffleUpcoming,
  trackAfter,
  trackBefore,
  trackToWarm,
  upcoming,
} from './queue';

const track = (id: string): Track => ({ id, title: id, artist: '', thumbnail: null, duration: 1 });
const [a, b, c, d, e] = ['a', 'b', 'c', 'd', 'e'].map(track) as [Track, Track, Track, Track, Track];
const queue = [a, b, c, d];

describe('unplayable tracks', () => {
  it('allows three skips, including the first two in repeat-all', () => {
    expect(canSkipFailure(503, 0, 'off')).toBe(true);
    expect(canSkipFailure(404, 2, 'all')).toBe(true);
    expect(canSkipFailure(503, 3, 'off')).toBe(false);
  });

  it('stops on repeat-one, offline, account errors or rate limits', () => {
    expect(canSkipFailure(503, 0, 'one')).toBe(false);
    for (const status of [0, 401, 403, 429, 502])
      expect(canSkipFailure(status, 0, 'off')).toBe(false);
  });
});
const ids = (tracks: Track[]) => tracks.map((item) => item.id).join('');

describe('fetching the next track ahead', () => {
  it('waits until the current track has played a little, or is nearly over', () => {
    expect(trackToWarm(queue, a, 'off', 4, 200)).toBeNull();
    expect(trackToWarm(queue, a, 'off', 10, 200)).toBe(b);
    expect(trackToWarm(queue, a, 'off', 171, 200)).toBe(b);
    // A track shorter than the window is "nearly over" from its first second.
    expect(trackToWarm(queue, a, 'off', 1, 20)).toBe(b);
    // Its length still unknown, the time played is enough.
    expect(trackToWarm(queue, a, 'off', 12, Number.NaN)).toBe(b);
  });

  it('follows the same order playback will', () => {
    expect(trackToWarm(queue, d, 'off', 199, 200)).toBeNull();
    expect(trackToWarm(queue, d, 'all', 199, 200)).toBe(a);
    expect(trackToWarm(queue, e, 'off', 199, 200)).toBeNull();
  });

  it('fetches nothing for a track on repeat, alone in its queue, or only just begun', () => {
    expect(trackToWarm(queue, a, 'one', 199, 200)).toBeNull();
    expect(trackToWarm([a], a, 'all', 199, 200)).toBeNull();
    expect(trackToWarm(queue, a, 'off', 5, Number.NaN)).toBeNull();
    expect(trackToWarm(queue, a, 'off', 5, Number.POSITIVE_INFINITY)).toBeNull();
    expect(trackToWarm(queue, a, 'off', 0, 0)).toBeNull();
  });
});

describe('navigation', () => {
  it('lists what comes after the current track', () => {
    expect(ids(upcoming(queue, b))).toBe('cd');
    expect(upcoming(queue, null)).toEqual([]);
    expect(upcoming(queue, e)).toEqual([]);
  });

  it('moves forward and wraps only when repeating all', () => {
    expect(trackAfter(queue, a, 'off')).toBe(b);
    expect(trackAfter(queue, d, 'off')).toBeNull();
    expect(trackAfter(queue, d, 'all')).toBe(a);
    expect(trackAfter(queue, e, 'all')).toBeNull();
  });

  it('moves backward and stops at the start', () => {
    expect(trackBefore(queue, c)).toBe(b);
    expect(trackBefore(queue, a)).toBeNull();
  });
});

describe('editing', () => {
  it('inserts right after the current track, moving duplicates', () => {
    expect(ids(insertNext(queue, b, e))).toBe('abecd');
    expect(ids(insertNext(queue, b, d))).toBe('abdc');
    expect(ids(insertNext(queue, b, a))).toBe('bacd');
    expect(ids(insertNext(queue, b, b))).toBe('abcd');
  });

  it('appends once', () => {
    expect(ids(append(queue, e))).toBe('abcde');
    expect(ids(append(queue, c))).toBe('abcd');
  });

  it('removes waiting tracks but never the current one', () => {
    expect(ids(remove(queue, b, 'd'))).toBe('abc');
    expect(ids(remove(queue, b, 'b'))).toBe('abcd');
  });
});

describe('shuffle', () => {
  it('reorders only what is still to come', () => {
    const shuffled = shuffleUpcoming([a, b, c, d, e], b, () => 0);
    expect(ids(shuffled).slice(0, 2)).toBe('ab');
    expect(ids(shuffled).slice(2).split('').sort().join('')).toBe('cde');
    expect(ids(shuffled)).not.toBe('abcde');
  });

  it('restores the original order and keeps later additions last', () => {
    const shuffled = [a, b, d, e, c];
    expect(ids(restoreOrder(shuffled, b, [a, b, c, d]))).toBe('abcde');
  });
});

describe('reordering', () => {
  const long = [a, b, c, d, e];

  it('puts the waiting tracks in the order asked for', () => {
    expect(ids(reorderUpcoming(long, b, ['e', 'c', 'd']))).toBe('abecd');
  });

  it('never moves what has played or is playing', () => {
    expect(ids(reorderUpcoming(long, c, ['a', 'e', 'd', 'b']))).toBe('abced');
  });

  it('keeps waiting tracks that were not named, after the named ones', () => {
    expect(ids(reorderUpcoming(long, a, ['d', 'b']))).toBe('adbce');
  });

  it('ignores names it does not know', () => {
    expect(ids(reorderUpcoming(long, a, ['zzz', 'c']))).toBe('acbde');
  });

  it('moves one waiting track a place at a time', () => {
    expect(ids(moveUpcoming(long, a, 'd', -1))).toBe('abdce');
    expect(ids(moveUpcoming(long, a, 'd', 1))).toBe('abced');
  });

  it('stops at both ends of what is waiting', () => {
    expect(ids(moveUpcoming(long, b, 'c', -1))).toBe('abcde');
    expect(ids(moveUpcoming(long, b, 'e', 1))).toBe('abcde');
    expect(ids(moveUpcoming(long, c, 'a', 1))).toBe('abcde');
    expect(ids(moveUpcoming(long, a, 'nope', 1))).toBe('abcde');
  });
});
