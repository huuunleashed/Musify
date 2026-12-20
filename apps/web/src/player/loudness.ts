import { fetchLoudness } from '@/lib/api';
import { appleTouch } from '@/lib/device';
import { queryClient } from '@/lib/queryClient';
import { connectGraph, currentGraph } from './audioGraph';
import { amplitudeFor, trackGain } from './volume';

const STORAGE = 'musify.loudness.v1';
const RETRY_MS = [6000, 10000, 19000];

function valid(value: unknown): value is number {
  return typeof value === 'number' && value >= -24 && value <= 0;
}

function readLevels(): Map<string, number> {
  const levels = new Map<string, number>();
  try {
    const data: unknown = JSON.parse(localStorage.getItem(STORAGE) ?? '[]');
    if (Array.isArray(data)) {
      for (const pair of data.slice(-2048)) {
        if (Array.isArray(pair) && typeof pair[0] === 'string' && valid(pair[1])) {
          levels.set(pair[0], pair[1]);
        }
      }
    }
  } catch {
    // Storage can be disabled.
  }
  return levels;
}
const levels = readLevels();

/** A downloaded track needs its correction before the device goes offline.
 * Polling never opens a stream. A late reply can only update its own track. */
export function loadLevel(id: string, ready?: (db: number) => void): () => void {
  let cancelled = false;
  const stopped = () => cancelled;
  let timer: number | undefined;
  const ask = async (attempt: number) => {
    if (stopped() || !navigator.onLine) return;
    try {
      const { gainDb } = await queryClient.query({
        queryKey: ['loudness', id],
        queryFn: ({ signal }) => fetchLoudness(id, signal),
        retry: false,
        staleTime: 0,
      });
      if (valid(gainDb)) {
        levels.set(id, gainDb);
        if (levels.size > 2048) levels.delete(levels.keys().next().value ?? '');
        if (!stopped()) ready?.(gainDb);
        localStorage.setItem(STORAGE, JSON.stringify([...levels]));
      } else if (!stopped()) {
        const delay = RETRY_MS[attempt];
        if (delay !== undefined) timer = window.setTimeout(() => void ask(attempt + 1), delay);
      }
    } catch {
      // Older servers and private browsing must not stop playback.
    }
  };
  if (!levels.has(id)) void ask(0);
  return () => {
    cancelled = true;
    window.clearTimeout(timer);
  };
}

/** Keep the player's slider independent of the per-track adjustment. */
export class TrackVolume {
  private gain = 1;
  private timer?: number;
  private cancel?: () => void;

  constructor(private readonly slider: () => number) {}

  apply(el: HTMLAudioElement) {
    el.volume = amplitudeFor(this.slider()) * (appleTouch ? 1 : this.gain);
  }

  private adjust(el: HTMLAudioElement, target: number, glide: boolean) {
    window.clearInterval(this.timer);
    if (appleTouch) {
      const graph = currentGraph();
      if (graph) {
        const { gain } = graph.normalization;
        const now = graph.context.currentTime;
        gain.cancelScheduledValues(now);
        if (glide) gain.setTargetAtTime(target, now, 0.25);
        else gain.setValueAtTime(target, now);
      }
      return;
    }
    const from = this.gain;
    if (!glide || el.paused || target === from) {
      this.gain = target;
      this.apply(el);
      return;
    }
    const start = performance.now();
    this.timer = window.setInterval(() => {
      const t = Math.min(1, (performance.now() - start) / 1200);
      this.gain = from + t * (target - from);
      this.apply(el);
      if (t === 1) window.clearInterval(this.timer);
    }, 40);
  }

  select(el: HTMLAudioElement, id: string, enabled: boolean, local: boolean, glide = false) {
    this.cancel?.();
    if (appleTouch && enabled) connectGraph(el);
    this.adjust(el, enabled ? trackGain(levels.get(id)) : 1, glide);
    if (enabled && !local) {
      this.cancel = loadLevel(id, (db) => this.adjust(el, trackGain(db), true));
    }
  }
}
