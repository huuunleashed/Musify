import { describe, expect, it } from 'vitest';
import { readServerPlays } from './data';

describe('reading the server plays', () => {
  it('keeps rows with an id and a time, and keys what came before', () => {
    const { plays, earlier } = readServerPlays({
      plays: [
        { trackId: 'aaaaaaaaaaa', title: 'aaaaaaaaaaa', artist: '', duration: 0, at: 5 },
        { trackId: 'bbbbbbbbbbb', title: 'Payphone', artist: 'Maroon 5', duration: 231, at: 9 },
        { trackId: '', at: 1 },
        { trackId: 'ccccccccccc' },
        'junk',
      ],
      earlier: { tracks: ['zzzzzzzzzzz', 4], artists: ['Đen, JustaTee'] },
    });
    expect(plays).toHaveLength(2);
    expect(plays[0]?.track).toMatchObject({
      title: 'Bài hát chưa rõ tên',
      artist: 'Không rõ nghệ sĩ',
      duration: null,
    });
    expect(plays[1]?.track.duration).toBe(231);
    expect([...earlier.tracks]).toEqual(['zzzzzzzzzzz']);
    expect(earlier.artists.size).toBe(2);
  });

  it('copes with an empty answer', () => {
    expect(readServerPlays({}).plays).toEqual([]);
  });
});
