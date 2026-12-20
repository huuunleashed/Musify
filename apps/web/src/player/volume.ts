/**
 * The volume slider and what the ear hears. Loudness follows roughly the
 * logarithm of amplitude, so a slider that sets amplitude directly spends most
 * of its travel near "loud". Squaring it gives an even feel: halfway is a quarter
 * of the amplitude (about −12 dB), which sounds like half as loud.
 */

/** Where the slider starts for someone who has never moved it. */
export const DEFAULT_VOLUME = 0.6;

/** Unmeasured audio and unexpected replies always leave the slider unchanged. */
export function trackGain(db: unknown): number {
  return typeof db === 'number' && db >= -24 && db <= 0 ? 10 ** (db / 20) : 1;
}

const clamp = (value: number) => (Number.isFinite(value) ? Math.max(0, Math.min(1, value)) : 0);

/** Element volume (amplitude, 0–1) for a slider position (0–1). */
export function amplitudeFor(level: number): number {
  const position = clamp(level);
  return position * position;
}

/** Slider position for an element volume: the inverse of `amplitudeFor`. */
export function levelFor(amplitude: number): number {
  return Math.sqrt(clamp(amplitude));
}
