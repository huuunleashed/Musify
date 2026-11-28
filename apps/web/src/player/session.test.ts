import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import { parseSession, serializeSession, trimQueue } from './session';

const track = (id: string, duration: number | null = 200): Track => ({
  id,
  title: `T ${id}`,
  artist: 'A',
  thumbnail: null,
  duration,
});

describe('session round trip', () => {
  it('restores the track, queue and position', () => {
    const saved = serializeSession({
      current: track('b'),
      queue: [track('a'), track('b'), track('c')],
      position: 63.7,
    });
    expect(parseSession(saved)).toEqual({
      current: track('b'),
      queue: [track('a'), track('b'), track('c')],
      position: 63,
    });
  });

  it('drops chart-only fields', () => {
    const saved = serializeSession({
      current: { ...track('a'), rank: 4, durationLabel: '3:20' },
      queue: [],
      position: 0,
    });
    expect(saved).not.toContain('rank');
  });
});

describe('parseSession', () => {
  it('rejects missing or malformed data', () => {
    expect(parseSession(null)).toBeNull();
    expect(parseSession('{')).toBeNull();
    expect(parseSession('{"current":{"id":5}}')).toBeNull();
  });

  it('puts the current track into the queue if it is not there', () => {
    const session = parseSession(
      JSON.stringify({ current: track('x'), queue: [track('a'), 'junk'] }),
    );
    expect(session?.queue.map((item) => item.id)).toEqual(['x', 'a']);
    expect(session?.position).toBe(0);
  });

  it('starts over when the saved position is at the very end', () => {
    const near = JSON.stringify({ current: track('a', 200), queue: [], position: 196 });
    expect(parseSession(near)?.position).toBe(0);
    const mid = JSON.stringify({ current: track('a', 200), queue: [], position: 120 });
    expect(parseSession(mid)?.position).toBe(120);
    const unknownLength = JSON.stringify({ current: track('a', null), queue: [], position: 500 });
    expect(parseSession(unknownLength)?.position).toBe(500);
  });
});

describe('trimQueue', () => {
  const long = Array.from({ length: 500 }, (_, index) => track(`t${index}`));

  it('leaves short queues alone', () => {
    expect(trimQueue(long.slice(0, 50), track('t3'))).toHaveLength(50);
  });

  it('keeps a window around the current track', () => {
    const trimmed = trimQueue(long, track('t300'));
    expect(trimmed).toHaveLength(200);
    expect(trimmed[0]?.id).toBe('t280');
    expect(trimmed.some((item) => item.id === 't300')).toBe(true);
  });

  it('stays inside the queue at either end', () => {
    expect(trimQueue(long, track('t2'))[0]?.id).toBe('t0');
    expect(trimQueue(long, track('t499')).at(-1)?.id).toBe('t499');
  });
});
