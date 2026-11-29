/** Where Conclude's plays come from: the server for a signed-in listener, else this device. */

import { api } from '@/lib/api';
import { creditedArtists, artistKey } from '@/library/stats';
import type { Earlier, Play } from './report';

interface RawPlay {
  trackId?: unknown;
  title?: unknown;
  artist?: unknown;
  thumbnail?: unknown;
  duration?: unknown;
  at?: unknown;
}

const text = (value: unknown) => (typeof value === 'string' ? value : '');

/** Reads `GET /api/me/plays`: rows without an id or a time are skipped. */
export function readServerPlays(raw: {
  plays?: unknown;
  earlier?: { tracks?: unknown; artists?: unknown };
}): { plays: Play[]; earlier: Earlier } {
  const rows: unknown[] = Array.isArray(raw.plays) ? raw.plays : [];
  const plays = rows.flatMap((item): Play[] => {
    const row = (typeof item === 'object' && item !== null ? item : {}) as RawPlay;
    const id = text(row.trackId);
    if (!id || typeof row.at !== 'number') return [];
    const title = text(row.title);
    return [
      {
        at: row.at,
        track: {
          id,
          // Plays logged before names were sent have the id as their title.
          title: title && title !== id ? title : 'Bài hát chưa rõ tên',
          artist: text(row.artist) || 'Không rõ nghệ sĩ',
          thumbnail: text(row.thumbnail) || null,
          duration: typeof row.duration === 'number' && row.duration > 0 ? row.duration : null,
        },
      },
    ];
  });
  const list = (value: unknown) =>
    Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];
  const artists = new Set<string>();
  for (const credit of list(raw.earlier?.artists)) {
    for (const name of creditedArtists(credit)) artists.add(artistKey(name));
  }
  return { plays, earlier: { tracks: new Set(list(raw.earlier?.tracks)), artists } };
}

export async function fetchServerPlays(
  from: number,
  to: number,
  signal?: AbortSignal,
): Promise<{ plays: Play[]; earlier: Earlier }> {
  const query = new URLSearchParams({ from: String(from), to: String(to) });
  const raw = await api<{ plays?: unknown; earlier?: { tracks?: unknown; artists?: unknown } }>(
    `/me/plays?${query.toString()}`,
    { signal },
  );
  return readServerPlays(raw);
}
