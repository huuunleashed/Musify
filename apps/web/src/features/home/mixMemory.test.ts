import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import { parseKept } from './mixMemory';

const track = (id: string) => ({ id, title: `Bài ${id}`, artist: 'Ai đó' }) as Track;

describe('parseKept', () => {
  it("gives back today's mixes", () => {
    const raw = JSON.stringify({ day: 20425, mixes: { discover: [track('a'), track('b')] } });
    expect(parseKept(raw, 20425).discover?.map((item) => item.id)).toEqual(['a', 'b']);
  });

  it("drops another day's mixes", () => {
    const raw = JSON.stringify({ day: 20424, mixes: { discover: [track('a')] } });
    expect(parseKept(raw, 20425)).toEqual({});
  });

  it('drops what is damaged or empty', () => {
    expect(parseKept('not json', 1)).toEqual({});
    expect(parseKept(null, 1)).toEqual({});
    const raw = JSON.stringify({
      day: 1,
      mixes: { discover: [{ id: 3 }], repeat: [], ok: [track('c')] },
    });
    expect(Object.keys(parseKept(raw, 1))).toEqual(['ok']);
  });
});
