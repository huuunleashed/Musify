/**
 * Tracks kept on the device for listening without a connection.
 *
 * A download is the whole audio file fetched from the stream endpoint and
 * written to IndexedDB (`db.ts`), with the iOS header fix applied (`mp4.ts`) and
 * the lyrics saved beside it. The player is told about local copies through
 * `setLocalAudio`, so it plays them instead of streaming.
 */

import { create } from 'zustand';
import { toast } from '@/design/toast';
import { fetchLyrics, getAuthToken, type Lyrics, type Track } from '@/lib/api';
import { setLocalAudio } from '@/player/store';
import { loadLevel } from '@/player/loudness';
import { listSaved, readAudio, removeAll, removeTrack, saveTrack } from './db';
import {
  isOutOfSpace,
  nextToStart,
  slimTrack,
  toQueue,
  type SavedTrack,
  type Transfer,
} from './model';
import { patchMp4Blob } from './mp4';
import { serverUrl } from '@/lib/server';

interface DownloadsState {
  /** False until the saved list has been read from the device. */
  ready: boolean;
  /** False when this browser gives the app no storage (some private modes). */
  supported: boolean;
  saved: Record<string, SavedTrack>;
  /** Downloads in flight, by track id. */
  active: Record<string, Transfer>;
  /** Asked for, waiting for a free slot. */
  waiting: Track[];
  /** Bytes the browser says this site uses and may use, when it will tell. */
  usage: number | null;
  quota: number | null;

  init: () => Promise<void>;
  download: (track: Track) => void;
  /** Queues every track of a list that is not on the device yet. Returns how many. */
  downloadAll: (tracks: readonly Track[]) => number;
  cancel: (id: string) => void;
  remove: (id: string) => Promise<void>;
  clear: () => Promise<void>;
}

/** How often progress reaches the screen while bytes arrive. */
const PROGRESS_INTERVAL_MS = 200;

const aborts = new Map<string, AbortController>();
/** Tracks finished since the queue last ran dry, for one summary instead of a toast each. */
let finishedInBatch = 0;
let askedToPersist = false;

const without = <T>(record: Record<string, T>, id: string): Record<string, T> =>
  Object.fromEntries(Object.entries(record).filter(([key]) => key !== id));

export const useDownloads = create<DownloadsState>((set, get) => {
  const measure = async () => {
    try {
      const estimate = await navigator.storage.estimate();
      set({ usage: estimate.usage ?? null, quota: estimate.quota ?? null });
    } catch {
      // Not every browser reports this; the list still shows what each track takes.
    }
  };

  const taken = (id: string) => {
    const { saved, active, waiting } = get();
    return id in saved || id in active || waiting.some((track) => track.id === id);
  };

  const fetchAudio = async (track: Track, signal: AbortSignal): Promise<Blob> => {
    const token = getAuthToken();
    // `ahead`: when the server is busy, someone pressing play goes first.
    const path = `/api/stream/${encodeURIComponent(track.id)}?ahead=1`;
    const response = await fetch(serverUrl(path), {
      signal,
      // Listening may need an account; a download is listening later.
      headers: token ? { Authorization: `Bearer ${token}` } : undefined,
    });
    if (!response.ok) throw new Error(`stream answered ${response.status}`);
    const mime = response.headers.get('content-type')?.split(';')[0]?.trim() || 'audio/mp4';
    const length = Number(response.headers.get('content-length'));
    const total = Number.isFinite(length) && length > 0 ? length : null;
    if (!response.body) return response.blob();

    const reader = response.body.getReader();
    const chunks: Uint8Array<ArrayBuffer>[] = [];
    let received = 0;
    let shownAt = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      received += value.byteLength;
      const now = performance.now();
      if (now - shownAt >= PROGRESS_INTERVAL_MS) {
        shownAt = now;
        set({ active: { ...get().active, [track.id]: { track, received, total } } });
      }
    }
    return new Blob(chunks, { type: mime });
  };

  const run = async (track: Track) => {
    const controller = new AbortController();
    aborts.set(track.id, controller);
    set({ active: { ...get().active, [track.id]: { track, received: 0, total: null } } });
    try {
      const raw = await fetchAudio(track, controller.signal);
      if (raw.size === 0) throw new Error('empty audio');
      const audio = await patchMp4Blob(raw);
      // Best effort: a track is worth keeping even when its lyrics cannot be had.
      const lyrics: Lyrics | null | undefined = await fetchLyrics(track, controller.signal).catch(
        () => undefined,
      );
      controller.signal.throwIfAborted();
      const saved: SavedTrack = {
        id: track.id,
        track: slimTrack(track),
        size: audio.size,
        mime: audio.type || 'audio/mp4',
        savedAt: Date.now(),
        lyrics,
      };
      await saveTrack(saved, audio);
      loadLevel(track.id);
      set({ saved: { ...get().saved, [track.id]: saved } });
      finishedInBatch += 1;
    } catch (error) {
      if (controller.signal.aborted) return;
      toast(
        isOutOfSpace(error)
          ? 'Máy hết chỗ lưu. Xóa bớt nhạc đã tải rồi thử lại.'
          : `Không tải được “${track.title}”`,
      );
    } finally {
      aborts.delete(track.id);
      set({ active: without(get().active, track.id) });
      pump();
    }
  };

  /** Starts as many waiting downloads as there are free slots. */
  const pump = () => {
    const { waiting, active } = get();
    const starting = nextToStart(waiting, Object.keys(active).length);
    if (starting.length > 0) {
      set({ waiting: waiting.slice(starting.length) });
      for (const track of starting) void run(track);
      return;
    }
    if (waiting.length === 0 && Object.keys(active).length === 0 && finishedInBatch > 0) {
      toast(finishedInBatch === 1 ? 'Đã tải xong 1 bài' : `Đã tải xong ${finishedInBatch} bài`);
      finishedInBatch = 0;
      void measure();
    }
  };

  const enqueue = (tracks: Track[]) => {
    if (tracks.length === 0) return;
    if (!askedToPersist) {
      askedToPersist = true;
      // Asks the browser not to evict the downloads when the disk runs low.
      void navigator.storage.persist().catch(() => false);
    }
    set({ waiting: [...get().waiting, ...tracks] });
    pump();
  };

  return {
    ready: false,
    supported: true,
    saved: {},
    active: {},
    waiting: [],
    usage: null,
    quota: null,

    init: async () => {
      try {
        const rows = await listSaved();
        set({ ready: true, saved: Object.fromEntries(rows.map((row) => [row.id, row])) });
        void measure();
      } catch {
        set({ ready: true, supported: false });
      }
    },

    download: (track) => {
      if (!get().supported) {
        toast('Trình duyệt này không cho lưu nhạc để nghe offline.');
        return;
      }
      enqueue(toQueue([track], taken));
    },

    downloadAll: (tracks) => {
      if (!get().supported) {
        toast('Trình duyệt này không cho lưu nhạc để nghe offline.');
        return 0;
      }
      const fresh = toQueue(tracks, taken);
      enqueue(fresh);
      return fresh.length;
    },

    cancel: (id) => {
      set({ waiting: get().waiting.filter((track) => track.id !== id) });
      aborts.get(id)?.abort();
    },

    remove: async (id) => {
      await removeTrack(id);
      set({ saved: without(get().saved, id) });
      void measure();
    },

    clear: async () => {
      for (const controller of aborts.values()) controller.abort();
      set({ waiting: [] });
      await removeAll();
      set({ saved: {} });
      void measure();
    },
  };
});

/** Lyrics saved with a download: undefined when there is no saved answer. */
export function savedLyrics(id: string): Lyrics | null | undefined {
  return useDownloads.getState().saved[id]?.lyrics;
}

/** Selector: is this track on the device? */
export const isSaved = (id: string) => (state: DownloadsState) => id in state.saved;

// The player asks here before it streams.
setLocalAudio({
  has: (id) => id in useDownloads.getState().saved,
  open: async (id) => {
    const audio = await readAudio(id).catch(() => null);
    return audio ? URL.createObjectURL(audio) : null;
  },
});
