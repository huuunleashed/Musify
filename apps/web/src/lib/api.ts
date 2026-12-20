/** Typed client for the Musify HTTP API. Shapes are recorded in docs/api-contract.md. */

import { serverUrl } from './server';

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
    /** The parsed error body, for the few callers that need more than the message. */
    readonly body?: unknown,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

let authToken: string | null = null;

/** Sets (or clears) the bearer token sent with every request. Held in memory only. */
export function setAuthToken(token: string | null): void {
  authToken = token;
}

/** For the one caller that cannot send a header: a WebSocket handshake. */
export function getAuthToken(): string | null {
  return authToken;
}

/**
 * Trades the device cookie for a fresh token; resolves to whether it did. Set by
 * the account store, so a token that ran out (or a server that restarted with
 * a new key) costs one silent round trip instead of a sign-out.
 */
let refreshSession: (() => Promise<boolean>) | null = null;
let refreshing: Promise<boolean> | null = null;

export function setSessionRefresher(refresher: (() => Promise<boolean>) | null): void {
  refreshSession = refresher;
}

function renewOnce(): Promise<boolean> {
  if (!refreshSession) return Promise.resolve(false);
  refreshing ??= refreshSession().finally(() => {
    refreshing = null;
  });
  return refreshing;
}

/** What to tell a person when the server answered with an error and no explanation. */
export function statusMessage(status: number): string {
  if (status === 502 || status === 503 || status === 504) {
    return 'Máy chủ chưa sẵn sàng. Thử lại sau giây lát.';
  }
  if (status === 429) return 'Bạn thao tác hơi nhanh. Chờ một chút rồi thử lại.';
  if (status >= 500) return 'Máy chủ đang gặp sự cố. Thử lại sau giây lát.';
  if (status === 404) return 'Không tìm thấy nội dung này.';
  return `Yêu cầu không thành công (mã ${status}).`;
}

async function send(path: string, init: RequestInit | undefined): Promise<Response> {
  const headers = new Headers(init?.headers);
  if (!headers.has('Accept')) headers.set('Accept', 'application/json');
  if (authToken && !headers.has('Authorization'))
    headers.set('Authorization', `Bearer ${authToken}`);
  try {
    return await fetch(serverUrl(`/api${path}`), { ...init, headers });
  } catch (failure) {
    // A cancelled request is not an error to report; let the caller see it as it is.
    if (failure instanceof DOMException && failure.name === 'AbortError') throw failure;
    throw new ApiError(
      0,
      navigator.onLine
        ? 'Không kết nối được tới máy chủ.'
        : 'Bạn đang ngoại tuyến. Nhạc đã tải về vẫn phát được.',
    );
  }
}

export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  // Sign-in routes are what renewal calls; renewing on their answer would wait on itself.
  const renewable = !path.startsWith('/auth/') && !new Headers(init?.headers).has('Authorization');
  const sentToken = renewable ? authToken : null;
  let response = await send(path, init);
  // The session's token was refused: renew it once and ask again.
  if (response.status === 401 && sentToken !== null && (await renewOnce()) && authToken) {
    response = await send(path, init);
  }
  if (!response.ok) {
    // Proxies answer with pages and status texts in English; say it in the app's words.
    let message = statusMessage(response.status);
    let body: { error?: unknown } | undefined;
    try {
      body = (await response.json()) as { error?: unknown };
      if (typeof body.error === 'string') message = body.error;
    } catch {
      // Non-JSON error body: keep the status text.
    }
    throw new ApiError(response.status, message, body);
  }
  return (await response.json()) as T;
}

function query(params: Record<string, string | number | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== '') search.set(key, String(value));
  }
  return search.toString();
}

// --- Tracks ------------------------------------------------------------------

export function fetchLoudness(id: string, signal: AbortSignal) {
  return api<{ gainDb: number | null }>(`/loudness/${encodeURIComponent(id)}`, { signal });
}

export interface Track {
  /** 11-character YouTube video id. */
  id: string;
  title: string;
  artist: string;
  thumbnail: string | null;
  /** Seconds. */
  duration: number | null;
  durationLabel?: string;
  rank?: number;
}

// --- Charts ------------------------------------------------------------------

export const CHART_REGIONS = [
  { id: 'vn', label: 'Việt Nam' },
  { id: 'global', label: 'Toàn cầu' },
  { id: 'usuk', label: 'US-UK' },
  { id: 'kr', label: 'Hàn Quốc' },
  { id: 'cn', label: 'Hoa Ngữ' },
  { id: 'jp', label: 'Nhật Bản' },
] as const;

export type ChartRegion = (typeof CHART_REGIONS)[number]['id'];

export interface ChartResponse {
  region: ChartRegion;
  meta: { id: string; label: string; title: string; subtitle: string };
  updatedAt: number;
  results: Track[];
  cached: boolean;
}

export function fetchChart(region: ChartRegion, limit = 50, signal?: AbortSignal) {
  return api<ChartResponse>(`/charts?${query({ region, limit })}`, { signal });
}

// --- Search and artists ------------------------------------------------------

export interface ArtistSummary {
  /** YouTube channel id. */
  id: string;
  name: string;
  thumbnail: string | null;
  subscribers?: string;
  subtitle?: string;
  description?: string;
  songCount?: number;
}

export interface SearchResponse {
  query: string;
  results: Track[];
  /** The server only promotes artists to the top slot today. */
  topResult: { type: string; artist?: ArtistSummary } | null;
  artists: ArtistSummary[];
  totalResults: number;
  hasMore: boolean;
  offset: number;
  limit: number;
}

export const SEARCH_PAGE_SIZE = 20;

export function fetchSearch(q: string, offset = 0, signal?: AbortSignal) {
  return api<SearchResponse>(`/search?${query({ q, limit: SEARCH_PAGE_SIZE, offset })}`, {
    signal,
  });
}

export interface ArtistProfile {
  id: string;
  name: string;
  description: string;
  subscribers: string;
  thumbnail: string | null;
  songs: Track[];
  relatedArtists: ArtistSummary[];
}

export function fetchArtist(id: string, signal?: AbortSignal) {
  return api<ArtistProfile>(`/artist/${encodeURIComponent(id)}`, { signal });
}

/** Finds an artist by display name. `artist` is null when nothing matches. */
export function resolveArtist(name: string, signal?: AbortSignal) {
  return api<{ artist: ArtistSummary | null }>(`/artist/resolve?${query({ name })}`, { signal });
}

// --- Recommendations ---------------------------------------------------------

export interface RecommendationsResponse {
  trackId: string;
  cached: boolean;
  results: Track[];
}

export function fetchRecommendations(trackId: string, limit = 20, signal?: AbortSignal) {
  return api<RecommendationsResponse>(`/recommendations?${query({ trackId, limit })}`, { signal });
}

export interface PersonalRequest {
  seeds: readonly string[];
  artists: readonly string[];
  genres: readonly string[];
  exclude: readonly string[];
  limit?: number;
  /** A different number gives a different mix of the same taste. */
  shuffleSeed?: number;
}

export interface PersonalResponse {
  cached: boolean;
  basis: { artists: string[]; genres: string[] };
  results: Track[];
}

/** A shelf of suggestions for a listener's taste (see `library/taste.ts`). */
export function fetchPersonalized(request: PersonalRequest, signal?: AbortSignal) {
  return api<PersonalResponse>(
    `/recommendations/personalized?${query({
      seeds: request.seeds.join(','),
      artists: request.artists.join('|'),
      genres: request.genres.join('|'),
      exclude: request.exclude.join(','),
      limit: request.limit,
      shuffleSeed: request.shuffleSeed || undefined,
    })}`,
    { signal },
  );
}

// --- Playlist import ---------------------------------------------------------

/** A track read from a playlist link. Spotify's carry no id: they must be found by search. */
export interface ImportedTrack {
  id?: string;
  title: string;
  artist: string;
  thumbnail?: string;
  duration: number;
  /** Has a YouTube id and can be played as it is. */
  ready: boolean;
}

export interface ImportedList {
  source: 'youtube' | 'spotify';
  type: 'playlist' | 'album' | 'track';
  name: string;
  cover: string | null;
  tracks: ImportedTrack[];
  note: string | null;
  convertUrl: string | null;
  cached: boolean;
}

/** Reads a YouTube, YouTube Music or Spotify link. */
export function resolveImport(url: string, signal?: AbortSignal) {
  return api<ImportedList>('/import/resolve', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url }),
    signal,
  });
}

// --- Lyrics ------------------------------------------------------------------

export interface Lyrics {
  /** LRC text with `[mm:ss.xx]` stamps, when a timed version exists. */
  synced: string | null;
  plain: string | null;
  instrumental: boolean;
}

/** Resolves to null when the server has no lyrics for the track. */
export function fetchLyrics(track: Track, signal?: AbortSignal) {
  return api<Lyrics | null>(
    `/lyrics?${query({
      title: track.title,
      artist: track.artist,
      duration: track.duration ?? undefined,
    })}`,
    { signal },
  );
}

// --- Browsing: playlists, albums, moods and genres ---------------------------

export interface Collection {
  id: string;
  kind: 'playlist' | 'album';
  name: string;
  /** Who made it; empty when unknown. */
  subtitle: string;
  thumbnail: string | null;
  trackCount: number | null;
  year: number | null;
}

export interface CollectionPage extends Collection {
  description: string | null;
  tracks: Track[];
  related: Collection[];
}

export function fetchCollection(kind: Collection['kind'], id: string, signal?: AbortSignal) {
  return api<CollectionPage>(`/${kind}/${encodeURIComponent(id)}`, { signal });
}

export function searchCollections(q: string, kind: 'playlists' | 'albums', signal?: AbortSignal) {
  return api<{ query: string; results: Collection[] }>(
    `/search/collections?${query({ q, kind })}`,
    { signal },
  );
}

export function fetchSuggestions(q: string, signal?: AbortSignal) {
  return api<{ suggestions: string[] }>(`/search/suggestions?${query({ q })}`, { signal });
}

export interface GenreChip {
  id: string;
  name: string;
  /** `#rrggbb`. */
  color: string;
}

export function fetchGenres(signal?: AbortSignal) {
  return api<{ moods: GenreChip[]; genres: GenreChip[] }>('/browse/genres', { signal });
}

export interface GenrePage {
  id: string;
  name: string;
  sections: { title: string; items: Collection[] }[];
}

export function fetchGenre(id: string, signal?: AbortSignal) {
  return api<GenrePage>(`/browse/genre/${encodeURIComponent(id)}`, { signal });
}

export function fetchNewReleases(signal?: AbortSignal) {
  return api<{ albums: Collection[] }>('/browse/new', { signal });
}

export interface ChartsOverview {
  country: string;
  /** ISO codes YouTube Music has charts for. */
  countries: string[];
  top: Track[];
  trending: Track[];
  artists: ArtistSummary[];
  playlists: Collection[];
}

export function fetchChartsOverview(country: string, signal?: AbortSignal) {
  return api<ChartsOverview>(`/charts/overview?${query({ country })}`, { signal });
}
