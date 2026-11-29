/**
 * The equalizer as numbers: bands, presets, and the response curve the screen
 * draws. Pure, so the curve can be tested; `audioGraph.ts` turns the same
 * settings into Web Audio filters, whose formulas these mirror (the RBJ cookbook,
 * as the Web Audio specification uses them).
 */

/** Centre frequencies in Hz, one octave apart. */
export const EQ_BANDS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const EQ_LIMIT_DB = 12;
/** Quality of the eight middle bands: about one octave wide. */
export const EQ_Q = 1.41;

export type BandKind = 'lowshelf' | 'peaking' | 'highshelf';

/** The ends are shelves, so "more bass" lifts everything below, not a bump at 32 Hz. */
export function bandKind(index: number): BandKind {
  if (index === 0) return 'lowshelf';
  if (index === EQ_BANDS.length - 1) return 'highshelf';
  return 'peaking';
}

export function bandLabel(frequency: number): string {
  return frequency >= 1000 ? `${frequency / 1000}K` : String(frequency);
}

export interface EqPreset {
  id: string;
  label: string;
  gains: readonly number[];
}

export const EQ_PRESETS: readonly EqPreset[] = [
  { id: 'flat', label: 'Phẳng', gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { id: 'bass', label: 'Tăng trầm', gains: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] },
  { id: 'treble', label: 'Tăng bổng', gains: [0, 0, 0, 0, 0, 1, 2, 4, 5, 6] },
  { id: 'vocal', label: 'Giọng hát', gains: [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1] },
  { id: 'pop', label: 'Pop', gains: [-1, 1, 3, 4, 3, 0, -1, -1, 1, 2] },
  { id: 'rock', label: 'Rock', gains: [5, 4, 2, -1, -2, -1, 2, 3, 4, 4] },
  { id: 'edm', label: 'Điện tử', gains: [6, 5, 2, 0, -1, 1, 0, 2, 4, 5] },
  { id: 'hiphop', label: 'Hip-hop', gains: [5, 5, 3, 1, -1, -1, 1, 0, 2, 3] },
  { id: 'acoustic', label: 'Acoustic', gains: [3, 3, 2, 1, 1, 1, 2, 3, 2, 1] },
  { id: 'jazz', label: 'Jazz', gains: [3, 2, 1, 2, -1, -1, 0, 1, 2, 3] },
  { id: 'classical', label: 'Cổ điển', gains: [4, 3, 2, 1, -1, -1, 0, 2, 3, 4] },
  { id: 'night', label: 'Nghe khẽ', gains: [5, 4, 2, 0, 0, 0, 0, 1, 3, 4] },
];

export const FLAT_GAINS: readonly number[] = EQ_BANDS.map(() => 0);

export const clampGain = (db: number) =>
  Number.isFinite(db) ? Math.max(-EQ_LIMIT_DB, Math.min(EQ_LIMIT_DB, db)) : 0;

/**
 * Headroom for a curve that lifts: boosting bands on full-scale music clips, so
 * the preamp comes down by part of the largest boost.
 */
export function headroomFor(gains: readonly number[]): number {
  const peak = Math.max(0, ...gains);
  return -Math.round(peak * 0.6 * 2) / 2;
}

/** The preset whose curve this is, if any. */
export function presetOf(gains: readonly number[]): EqPreset | null {
  return (
    EQ_PRESETS.find((preset) =>
      preset.gains.every((gain, index) => Math.abs(gain - (gains[index] ?? 0)) < 0.01),
    ) ?? null
  );
}

interface Coefficients {
  b0: number;
  b1: number;
  b2: number;
  a0: number;
  a1: number;
  a2: number;
}

function coefficients(
  kind: BandKind,
  frequency: number,
  gainDb: number,
  sampleRate: number,
): Coefficients {
  const A = 10 ** (gainDb / 40);
  const w0 = (2 * Math.PI * frequency) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);
  if (kind === 'peaking') {
    const alpha = sin / (2 * EQ_Q);
    return {
      b0: 1 + alpha * A,
      b1: -2 * cos,
      b2: 1 - alpha * A,
      a0: 1 + alpha / A,
      a1: -2 * cos,
      a2: 1 - alpha / A,
    };
  }
  // Shelf slope 1, as Web Audio's shelves have.
  const alpha = (sin / 2) * Math.SQRT2;
  const root = 2 * Math.sqrt(A) * alpha;
  if (kind === 'lowshelf') {
    return {
      b0: A * (A + 1 - (A - 1) * cos + root),
      b1: 2 * A * (A - 1 - (A + 1) * cos),
      b2: A * (A + 1 - (A - 1) * cos - root),
      a0: A + 1 + (A - 1) * cos + root,
      a1: -2 * (A - 1 + (A + 1) * cos),
      a2: A + 1 + (A - 1) * cos - root,
    };
  }
  return {
    b0: A * (A + 1 + (A - 1) * cos + root),
    b1: -2 * A * (A - 1 + (A + 1) * cos),
    b2: A * (A + 1 + (A - 1) * cos - root),
    a0: A + 1 - (A - 1) * cos + root,
    a1: 2 * (A - 1 - (A + 1) * cos),
    a2: A + 1 - (A - 1) * cos - root,
  };
}

function magnitudeDb(c: Coefficients, frequency: number, sampleRate: number): number {
  const w = (2 * Math.PI * frequency) / sampleRate;
  const re = (x0: number, x1: number, x2: number) => x0 + x1 * Math.cos(w) + x2 * Math.cos(2 * w);
  const im = (x1: number, x2: number) => -(x1 * Math.sin(w) + x2 * Math.sin(2 * w));
  const numerator = re(c.b0, c.b1, c.b2) ** 2 + im(c.b1, c.b2) ** 2;
  const denominator = re(c.a0, c.a1, c.a2) ** 2 + im(c.a1, c.a2) ** 2;
  return 10 * Math.log10(numerator / denominator);
}

/** The whole chain's gain at `frequency`, in dB. */
export function responseAt(
  frequency: number,
  gains: readonly number[],
  preamp: number,
  sampleRate = 48_000,
): number {
  let total = preamp;
  EQ_BANDS.forEach((band, index) => {
    const gain = gains[index] ?? 0;
    if (gain === 0) return;
    total += magnitudeDb(
      coefficients(bandKind(index), band, gain, sampleRate),
      frequency,
      sampleRate,
    );
  });
  return total;
}

/** `count` frequencies spread evenly on a log scale from 20 Hz to 20 kHz. */
export function logFrequencies(count: number): number[] {
  const low = Math.log10(20);
  const high = Math.log10(20_000);
  return Array.from(
    { length: count },
    (_, index) => 10 ** (low + ((high - low) * index) / (count - 1)),
  );
}
