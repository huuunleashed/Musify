/**
 * Where visuals read the music's spectrum from.
 *
 * Usually it is the music itself, through an AnalyserNode. On iPhone and iPad
 * it cannot be: reading the music means routing the player through Web Audio,
 * and iOS stops that the moment the screen locks or the app is left, music and
 * all. There the visuals are given an imitation: a steady beat low down,
 * phrases in the middle and ticks on the off-beat up high. It moves like music
 * but does not follow the song, and the controls that offer it say so.
 */

export interface SpectrumReader {
  /** How many levels `read` fills. */
  readonly bins: number;
  /** The width of one level's band, in hertz. */
  readonly binHz: number;
  /** Fills `into` with levels from 0 to 255, as `getByteFrequencyData` does. */
  read: (into: Uint8Array<ArrayBuffer>) => void;
}

export function analyserReader(analyser: AnalyserNode): SpectrumReader {
  return {
    bins: analyser.frequencyBinCount,
    binHz: analyser.context.sampleRate / analyser.fftSize,
    read: (into) => analyser.getByteFrequencyData(into),
  };
}

const BINS = 1024;
const BIN_HZ = 48_000 / 2048;
/** 118 beats a minute: the middle of most pop. */
export const BEAT_SECONDS = 60 / 118;

export function imitationReader(
  clock: () => number = () => performance.now() / 1000,
): SpectrumReader {
  return {
    bins: BINS,
    binHz: BIN_HZ,
    read: (into) => imitateSpectrum(into, BIN_HZ, clock()),
  };
}

/** A smooth wander between 0 and 1 that does not repeat for minutes. */
function wander(seconds: number, seed: number): number {
  const sum =
    Math.sin(seconds * 0.83 + seed) * 0.5 +
    Math.sin(seconds * 1.91 + seed * 2.3) * 0.3 +
    Math.sin(seconds * 0.37 + seed * 4.1) * 0.2;
  return 0.5 + sum * 0.5;
}

/** How much a frequency belongs to a band: 1 inside, falling away an octave out. */
function share(hz: number, from: number, to: number): number {
  const outside = Math.max(0, Math.log2(from / hz), Math.log2(hz / to));
  return Math.exp(-outside * outside * 2);
}

/** Where a beat that recurs every `period` seconds is, from 0 to 1. */
const phase = (seconds: number, period: number) =>
  (((seconds % period) + period) % period) / period;

/** Fills `into` with what music might sound like `seconds` in. Pure. */
export function imitateSpectrum(
  into: Uint8Array<ArrayBuffer>,
  binHz: number,
  seconds: number,
): void {
  // A kick on each beat and a hi-hat between them, each struck and dying away.
  const kick = Math.exp(-phase(seconds, BEAT_SECONDS) * 6);
  const hat = Math.exp(-phase(seconds + BEAT_SECONDS / 2, BEAT_SECONDS) * 9);
  // Phrases rise and fall over seconds; the whole song swells over half a minute.
  const voice = 0.35 + 0.65 * wander(seconds, 1.3);
  const syllables = 0.85 + 0.15 * Math.sin(seconds * Math.PI * 2 * 4.2);
  const air = wander(seconds * 1.7, 5.2);
  const swell = 0.8 + 0.2 * Math.sin((seconds * Math.PI * 2) / 23);

  for (let bin = 0; bin < into.length; bin += 1) {
    const hz = Math.max(20, bin * binHz);
    const bass = share(hz, 40, 250);
    const middle = share(hz, 250, 2000);
    const high = share(hz, 2000, 12_000);
    const weight = bass + middle + high || 1;
    const motion =
      (bass * (0.45 + 0.55 * kick) +
        middle * voice * syllables +
        high * (0.25 + 0.35 * air + 0.4 * hat)) /
      weight;
    // Music is loudest low down and quieter each octave up; each level has a
    // colour of its own, so bars are not one smooth slope.
    const slope = 225 - 20 * Math.max(0, Math.log2(hz / 60));
    const timbre = 0.86 + 0.14 * Math.sin(bin * 1.7) * Math.sin(seconds * 0.9 + bin * 0.31);
    into[bin] = Math.round(Math.max(0, Math.min(255, slope * swell * motion * timbre)));
  }
}
