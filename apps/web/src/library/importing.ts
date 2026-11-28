/**
 * Turning a list from elsewhere into tracks that play here: a pasted song list,
 * a CSV export, or a link the server read. Entries without a YouTube id are
 * found by search, and only a result that plausibly is the song is taken.
 * Pure, apart from `findAll`, which is handed its search function.
 */

import type { ImportedTrack, Track } from '@/lib/api';

/** A song to find: from a pasted line, a CSV row, or a Spotify list. */
export interface Wanted {
  title: string;
  artist: string;
  duration?: number;
}

export const MAX_IMPORT = 1000;

/** Lower case, without accents, brackets or punctuation: for comparing titles. */
export function plain(text: string): string {
  return text
    .toLowerCase()
    .replace(/đ/g, 'd')
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .replace(/\(.*?\)|\[.*?\]/g, ' ')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/**
 * How well a search result matches what was asked for: 3 for the same title,
 * 1.5 for one title inside the other, plus one for each word of the artist
 * that appears. Zero means it is not the song.
 */
export function matchScore(wanted: Wanted, candidate: Pick<Track, 'title' | 'artist'>): number {
  const wantTitle = plain(wanted.title);
  const gotTitle = plain(candidate.title);
  const gotArtist = plain(candidate.artist);
  let score = 0;
  if (wantTitle && gotTitle === wantTitle) score += 3;
  else if (
    wantTitle &&
    gotTitle &&
    (gotTitle.includes(wantTitle) || wantTitle.includes(gotTitle))
  ) {
    score += 1.5;
  }
  for (const word of plain(wanted.artist).split(' ')) {
    if (word.length > 1 && (gotArtist.includes(word) || gotTitle.includes(word))) score += 1;
  }
  return score;
}

/** The result most likely to be the song, or null if none is. */
export function bestMatch<T extends Pick<Track, 'title' | 'artist'>>(
  wanted: Wanted,
  candidates: readonly T[],
): T | null {
  let best: T | null = null;
  let bestScore = 0;
  for (const candidate of candidates) {
    const score = matchScore(wanted, candidate);
    if (score > bestScore) {
      best = candidate;
      bestScore = score;
    }
  }
  return best;
}

/**
 * One song per line, in the forms people paste:
 *   1. Sơn Tùng M-TP - Lạc Trôi      • Đi Về Nhà | Đen
 *   Lạc Trôi by Sơn Tùng M-TP        Lạc Trôi
 * "A - B" is read as title, artist; the search finds it either way round.
 */
export function parseTextList(text: string): Wanted[] {
  const out: Wanted[] = [];
  for (const raw of text.split(/\r\n|\n|\r/)) {
    if (out.length >= MAX_IMPORT) break;
    const line = raw
      .trim()
      .replace(/^(?:#?\d+\s*[.):-]\s*|[-•*–—]\s+)/, '')
      .trim();
    if (!line) continue;
    const split = /^(.+?)\s+(?:-|—|–|\||by)\s+(.+)$/i.exec(line);
    if (split?.[1] && split[2]) out.push({ title: split[1].trim(), artist: split[2].trim() });
    else out.push({ title: line, artist: '' });
  }
  return out;
}

/** Splits one CSV line, honouring double-quoted fields. */
export function splitCsvLine(line: string): string[] {
  const fields: string[] = [];
  let current = '';
  let quoted = false;
  for (let i = 0; i < line.length; i += 1) {
    const char = line.charAt(i);
    if (quoted) {
      if (char === '"' && line.charAt(i + 1) === '"') {
        current += '"';
        i += 1;
      } else if (char === '"') quoted = false;
      else current += char;
    } else if (char === '"') quoted = true;
    else if (char === ',') {
      fields.push(current.trim());
      current = '';
    } else current += char;
  }
  fields.push(current.trim());
  return fields;
}

const TITLE_COLUMNS = ['track name', 'name', 'title', 'song', 'song name'];
const ARTIST_COLUMNS = ['artist name(s)', 'artist name', 'artist(s)', 'artist', 'artists'];

/**
 * A playlist exported as CSV (Exportify and the like). Throws with a message
 * for the listener when there is no title column.
 */
export function parseCsvList(text: string): Wanted[] {
  const lines = text.split(/\r\n|\n|\r/).filter((line) => line.trim());
  const [header, ...rows] = lines;
  if (!header) return [];
  const columns = splitCsvLine(header).map((name) => name.toLowerCase());
  const find = (names: readonly string[]) =>
    names.map((name) => columns.indexOf(name)).find((index) => index !== -1) ?? -1;
  const titleAt = find(TITLE_COLUMNS);
  const artistAt = find(ARTIST_COLUMNS);
  if (titleAt === -1) {
    throw new Error(
      'Không tìm thấy cột tên bài hát trong tệp CSV. Cần cột "Track Name" hoặc "Name".',
    );
  }
  const out: Wanted[] = [];
  for (const row of rows) {
    if (out.length >= MAX_IMPORT) break;
    const fields = splitCsvLine(row);
    const title = fields[titleAt]?.trim();
    // Exportify joins several artists with commas inside one quoted field.
    const artist = artistAt === -1 ? '' : (fields[artistAt] ?? '').trim();
    if (title) out.push({ title, artist });
  }
  return out;
}

/** A track read from a link that already plays here. */
export function readyTrack(track: ImportedTrack): Track | null {
  if (!track.ready || !track.id) return null;
  return {
    id: track.id,
    title: track.title,
    artist: track.artist,
    thumbnail: track.thumbnail ?? null,
    duration: track.duration || null,
  };
}

export interface Progress {
  done: number;
  total: number;
  found: number;
}

export interface Found {
  tracks: Track[];
  missing: Wanted[];
}

/** How long to wait when the server says there were too many searches. */
const SLOW_DOWN_MS = 8000;

/**
 * Finds every wanted song, a few searches at a time, keeping the list's order.
 * `search` should throw `{ status: 429 }`-like errors when told to slow down;
 * those are waited out and retried. Stops early, with what it has, if aborted.
 */
export async function findAll(
  wanted: readonly Wanted[],
  search: (query: string, signal: AbortSignal) => Promise<Track[]>,
  {
    signal,
    concurrency = 3,
    onProgress,
    wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)),
  }: {
    signal: AbortSignal;
    concurrency?: number;
    onProgress?: (progress: Progress) => void;
    wait?: (ms: number) => Promise<void>;
  },
): Promise<Found> {
  const results: (Track | null)[] = new Array<Track | null>(wanted.length).fill(null);
  /** Songs searched for to the end; after an abort the rest were never tried. */
  const settled: boolean[] = new Array<boolean>(wanted.length).fill(false);
  let next = 0;
  let done = 0;
  let found = 0;

  const attempt = async (query: string): Promise<Track[]> => {
    for (let tries = 0; ; tries += 1) {
      try {
        return await search(query, signal);
      } catch (error) {
        const status = (error as { status?: unknown }).status;
        if (signal.aborted || status !== 429 || tries >= 2) throw error;
        await wait(SLOW_DOWN_MS);
      }
    }
  };

  const stopped = () => signal.aborted;

  const findOne = async (song: Wanted): Promise<Track | null> => {
    const withArtist = song.artist ? `${song.title} ${song.artist}` : song.title;
    const match = bestMatch(song, await attempt(withArtist));
    if (match || !song.artist) return match;
    // Artists are spelled many ways; the title alone sometimes does better.
    return bestMatch(song, await attempt(song.title));
  };

  const worker = async () => {
    while (!signal.aborted) {
      const index = next;
      next += 1;
      const song = wanted[index];
      if (!song) return;
      try {
        const match = await findOne(song);
        results[index] = match;
        if (match) found += 1;
      } catch {
        // Counted as not found; one failed search does not stop the import.
      }
      // The search may have been cancelled while it was running.
      if (stopped()) return;
      settled[index] = true;
      done += 1;
      onProgress?.({ done, total: wanted.length, found });
    }
  };

  await Promise.all(Array.from({ length: Math.min(concurrency, wanted.length) }, worker));

  const tracks: Track[] = [];
  const missing: Wanted[] = [];
  results.forEach((match, index) => {
    const song = wanted[index];
    if (!settled[index] || !song) return;
    if (match) tracks.push(match);
    else missing.push(song);
  });
  return { tracks, missing };
}
