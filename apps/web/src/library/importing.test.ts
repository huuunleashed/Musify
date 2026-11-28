import { describe, expect, it } from 'vitest';
import type { Track } from '@/lib/api';
import {
  bestMatch,
  findAll,
  matchScore,
  parseCsvList,
  parseTextList,
  plain,
  readyTrack,
  splitCsvLine,
} from './importing';

const result = (id: string, title: string, artist: string): Track => ({
  id,
  title,
  artist,
  thumbnail: null,
  duration: 200,
});

describe('matching', () => {
  it('compares without accents, case or brackets', () => {
    expect(plain('Lạc Trôi (Official Music Video)')).toBe('lac troi');
    expect(plain('ĐI VỀ NHÀ [Lyrics]')).toBe('di ve nha');
  });

  it('scores the same song above a cover or a different one', () => {
    const wanted = { title: 'Lạc Trôi', artist: 'Sơn Tùng M-TP' };
    const same = matchScore(wanted, { title: 'Lạc Trôi', artist: 'Sơn Tùng M-TP' });
    const cover = matchScore(wanted, { title: 'Lạc Trôi (Cover)', artist: 'Someone' });
    const other = matchScore(wanted, { title: 'Hãy Trao Cho Anh', artist: 'Sơn Tùng M-TP' });
    expect(same).toBeGreaterThan(cover);
    expect(same).toBeGreaterThan(other);
  });

  it('takes the best result, or none when nothing plausibly is the song', () => {
    const wanted = { title: 'Babydoll', artist: 'Jamie Miller' };
    const right = result('b', 'Babydoll', 'Jamie Miller');
    expect(bestMatch(wanted, [result('a', 'Baby', 'Justin Bieber'), right])).toBe(right);
    expect(bestMatch(wanted, [result('c', 'Something Else', 'Nobody')])).toBeNull();
    expect(bestMatch(wanted, [])).toBeNull();
  });
});

describe('parseTextList', () => {
  it('reads the usual ways people write a song list', () => {
    expect(
      parseTextList(
        '1. Lạc Trôi - Sơn Tùng M-TP\n• Đi Về Nhà | Đen\n\nPayphone by Maroon 5\n#4) Chỉ Một Mình\n- Hai Triệu Năm — Đen',
      ),
    ).toEqual([
      { title: 'Lạc Trôi', artist: 'Sơn Tùng M-TP' },
      { title: 'Đi Về Nhà', artist: 'Đen' },
      { title: 'Payphone', artist: 'Maroon 5' },
      { title: 'Chỉ Một Mình', artist: '' },
      { title: 'Hai Triệu Năm', artist: 'Đen' },
    ]);
  });

  it('keeps a hyphen inside a title', () => {
    expect(parseTextList('Anti-Hero')).toEqual([{ title: 'Anti-Hero', artist: '' }]);
  });
});

describe('parseCsvList', () => {
  it('reads an Exportify file with quoted, comma-joined artists', () => {
    const csv =
      'Track URI,Track Name,Artist Name(s),Duration (ms)\r\n' +
      'spotify:track:1,"Hello, World","Artist A,Artist B",1000\r\n' +
      'spotify:track:2,"Say ""Hi""",C,2000\r\n';
    expect(parseCsvList(csv)).toEqual([
      { title: 'Hello, World', artist: 'Artist A,Artist B' },
      { title: 'Say "Hi"', artist: 'C' },
    ]);
  });

  it('says what is missing when there is no title column', () => {
    expect(() => parseCsvList('Foo,Bar\n1,2')).toThrow(/Track Name/);
  });

  it('splits a line the way a spreadsheet would', () => {
    expect(splitCsvLine('a, "b, c" ,d')).toEqual(['a', 'b, c', 'd']);
  });
});

describe('readyTrack', () => {
  it('turns a playable imported track into a library track', () => {
    expect(
      readyTrack({ id: 'abc', title: 'T', artist: 'A', thumbnail: 'x', duration: 0, ready: true }),
    ).toEqual({ id: 'abc', title: 'T', artist: 'A', thumbnail: 'x', duration: null });
    expect(readyTrack({ title: 'T', artist: 'A', duration: 3, ready: false })).toBeNull();
  });
});

describe('findAll', () => {
  const catalogue = [
    result('1', 'Lạc Trôi', 'Sơn Tùng M-TP'),
    result('2', 'Đi Về Nhà', 'Đen, JustaTee'),
    result('3', 'Payphone', 'Maroon 5'),
  ];
  const search = (query: string) =>
    Promise.resolve(catalogue.filter((track) => plain(query).includes(plain(track.title))));

  it('finds what it can, in the list’s order, and says what it could not', async () => {
    const seen: number[] = [];
    const found = await findAll(
      [
        { title: 'Payphone', artist: 'Maroon 5' },
        { title: 'Unknown Song', artist: 'Nobody' },
        { title: 'Lạc Trôi', artist: 'Sơn Tùng M-TP' },
      ],
      search,
      { signal: new AbortController().signal, onProgress: ({ done }) => seen.push(done) },
    );
    expect(found.tracks.map((track) => track.id)).toEqual(['3', '1']);
    expect(found.missing).toEqual([{ title: 'Unknown Song', artist: 'Nobody' }]);
    expect(seen.sort()).toEqual([1, 2, 3]);
  });

  it('waits and tries again when told to slow down', async () => {
    let calls = 0;
    const waits: number[] = [];
    const busy = (query: string) => {
      calls += 1;
      return calls === 1
        ? Promise.reject(Object.assign(new Error('busy'), { status: 429 }))
        : search(query);
    };
    const found = await findAll([{ title: 'Payphone', artist: 'Maroon 5' }], busy, {
      signal: new AbortController().signal,
      wait: (ms) => {
        waits.push(ms);
        return Promise.resolve();
      },
    });
    expect(found.tracks).toHaveLength(1);
    expect(waits).toHaveLength(1);
  });

  it('stops when cancelled and does not count untried songs as missing', async () => {
    const controller = new AbortController();
    const slow = async (query: string) => {
      controller.abort();
      return search(query);
    };
    const found = await findAll(
      [
        { title: 'Payphone', artist: 'Maroon 5' },
        { title: 'Lạc Trôi', artist: '' },
        { title: 'Đi Về Nhà', artist: '' },
      ],
      slow,
      { signal: controller.signal, concurrency: 1 },
    );
    expect(found.tracks).toEqual([]);
    expect(found.missing).toEqual([]);
  });
});
