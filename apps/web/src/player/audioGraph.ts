/**
 * The Web Audio path the player's element can be routed through: a preamp, the
 * equalizer's ten filters, and an analyser that visualisers read.
 *
 * It is made only when something needs it (the equalizer is on, or a visualiser
 * is showing, except on iPhone and iPad: see `requestSpectrum`), because once an
 * element is routed into an AudioContext it is heard only through it: a
 * suspended context means silence, and on iOS a context stops when the screen
 * locks. Browsers start a context only after the person has used the page, so it
 * is made after that, and resumed again on their next tap if it ever stalls.
 */

import { bandKind, EQ_BANDS, EQ_Q } from './equalizer';

export interface AudioGraph {
  context: AudioContext;
  preamp: GainNode;
  normalization: GainNode;
  bands: BiquadFilterNode[];
  analyser: AnalyserNode;
}

let graph: AudioGraph | null = null;
const listeners = new Set<() => void>();

// Older Safari has no userActivation; it is then left to the browser to refuse.
const hasUsedPage = () =>
  'userActivation' in navigator ? navigator.userActivation.hasBeenActive : true;

/** Resumes a context the browser suspended. Safe to call from any gesture. */
export function resumeAudio(): void {
  if (graph?.context.state === 'suspended') void graph.context.resume().catch(() => undefined);
}

/** The graph if it exists; never makes one. */
export function currentGraph(): AudioGraph | null {
  return graph;
}

/** Calls `listener` when the graph is made. Returns an unsubscribe. */
export function onGraph(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * Routes `element` through the graph, making it on first use. Null when Web
 * Audio is missing or the page has not been used yet (the context could not start).
 */
export function connectGraph(element: HTMLAudioElement): AudioGraph | null {
  if (graph) return graph;
  if (typeof AudioContext === 'undefined' || !hasUsedPage()) return null;
  try {
    const context = new AudioContext({ latencyHint: 'playback' });
    const source = context.createMediaElementSource(element);
    const preamp = context.createGain();
    const normalization = context.createGain();
    const bands = EQ_BANDS.map((frequency, index) => {
      const filter = context.createBiquadFilter();
      filter.type = bandKind(index);
      filter.frequency.value = frequency;
      filter.Q.value = EQ_Q;
      filter.gain.value = 0;
      return filter;
    });
    const analyser = context.createAnalyser();
    analyser.fftSize = 2048;
    analyser.smoothingTimeConstant = 0.82;

    let tail: AudioNode = source.connect(normalization).connect(preamp);
    for (const band of bands) tail = tail.connect(band);
    tail.connect(analyser);
    analyser.connect(context.destination);

    graph = { context, preamp, normalization, bands, analyser };
    if (context.state === 'suspended') void context.resume().catch(() => undefined);
    // If the browser held the context back anyway, the next tap or key starts it.
    const wake = () => resumeAudio();
    window.addEventListener('pointerdown', wake, { capture: true });
    window.addEventListener('keydown', wake, { capture: true });
    for (const listener of listeners) listener();
    return graph;
  } catch {
    return null;
  }
}

/** Sets the preamp and band gains, in dB. Gliding briefly avoids clicks. */
export function applyGains(preampDb: number, gains: readonly number[]): void {
  if (!graph) return;
  const now = graph.context.currentTime;
  graph.preamp.gain.setTargetAtTime(10 ** (preampDb / 20), now, 0.02);
  graph.bands.forEach((band, index) => {
    band.gain.setTargetAtTime(gains[index] ?? 0, now, 0.02);
  });
}
