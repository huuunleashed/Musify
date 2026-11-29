/**
 * The listener's equalizer settings, kept on this device: they depend on the
 * headphones or speakers in use, so they are not synced to the account.
 */

import { create } from 'zustand';
import { appleTouch } from '@/lib/device';
import { applyGains, connectGraph, currentGraph, onGraph } from './audioGraph';
import { clampGain, EQ_BANDS, EQ_LIMIT_DB, EQ_PRESETS, FLAT_GAINS, headroomFor } from './equalizer';
import { analyserReader, imitationReader, type SpectrumReader } from './spectrum';
import { usePlayer } from './store';

const STORAGE_KEY = 'musify.equalizer.v1';

interface Saved {
  enabled: boolean;
  gains: number[];
  preamp: number;
}

interface EqualizerState extends Saved {
  setEnabled: (enabled: boolean) => void;
  setGain: (index: number, db: number) => void;
  setPreamp: (db: number) => void;
  applyPreset: (id: string) => void;
  reset: () => void;
}

function load(): Saved {
  const fallback: Saved = { enabled: false, gains: [...FLAT_GAINS], preamp: 0 };
  try {
    const raw = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null') as Partial<
      Record<keyof Saved, unknown>
    > | null;
    if (!raw) return fallback;
    const gains =
      Array.isArray(raw.gains) && raw.gains.length === EQ_BANDS.length
        ? raw.gains.map((gain) => clampGain(Number(gain)))
        : fallback.gains;
    return {
      enabled: raw.enabled === true,
      gains,
      preamp: typeof raw.preamp === 'number' ? clampGain(raw.preamp) : 0,
    };
  } catch {
    return fallback;
  }
}

export const useEqualizer = create<EqualizerState>((set, get) => {
  const save = () => {
    const { enabled, gains, preamp } = get();
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify({ enabled, gains, preamp }));
    } catch {
      // Storage blocked: the settings last until the page closes.
    }
  };
  const update = (change: Partial<Saved>) => {
    set(change);
    save();
  };

  return {
    ...load(),
    setEnabled: (enabled) => {
      // Turned on by a tap: the moment a browser lets an audio context start.
      if (enabled) connectGraph(usePlayer.getState().audioElement());
      update({ enabled });
    },
    setGain: (index, db) => {
      const gains = [...get().gains];
      gains[index] = clampGain(db);
      update({ gains });
    },
    setPreamp: (db) => update({ preamp: Math.max(-EQ_LIMIT_DB, Math.min(EQ_LIMIT_DB, db)) }),
    applyPreset: (id) => {
      const preset = EQ_PRESETS.find((item) => item.id === id);
      if (preset) update({ gains: [...preset.gains], preamp: headroomFor(preset.gains) });
    },
    reset: () => update({ gains: [...FLAT_GAINS], preamp: 0 }),
  };
});

/**
 * What visuals read: the music itself, making the audio graph if it can.
 * Not on iPhone and iPad, where the graph stops the music once the app is
 * left: there they get an imitation, unless the equalizer has made the graph
 * already.
 */
export function requestSpectrum(): SpectrumReader {
  const analyser = appleTouch
    ? currentGraph()?.analyser
    : connectGraph(usePlayer.getState().audioElement())?.analyser;
  return analyser ? analyserReader(analyser) : imitationReader();
}

let started = false;

/**
 * Keeps the audio graph in step with the settings. With the equalizer on, the
 * graph is made when playback starts (a tap, so the context may start); while it
 * is off the filters sit flat, which is the same as no filters.
 */
export function startEqualizer(): void {
  if (started) return;
  started = true;
  const sync = () => {
    const { enabled, gains, preamp } = useEqualizer.getState();
    applyGains(enabled ? preamp : 0, enabled ? gains : FLAT_GAINS);
  };
  useEqualizer.subscribe(sync);
  onGraph(sync);
  usePlayer.subscribe((state, previous) => {
    if (state.status === previous.status || currentGraph()) return;
    if (
      useEqualizer.getState().enabled &&
      (state.status === 'loading' || state.status === 'playing')
    ) {
      connectGraph(state.audioElement());
    }
  });
}
