/**
 * Relax mode's sound wave, drawn the way Siri draws its own: smooth because the
 * shape is made, not sampled. Each colour is a few soft bumps (a ripple under
 * a bell) that swell in, ripple, fade and are replaced; the music only sets how
 * tall they stand, eased. A bell over the whole width pins both ends to the
 * straight line, so the motion gathers in the middle. Pure; the widget draws it.
 *
 * Drawing the real waveform instead, even low-passed and lined up frame to
 * frame, jumped too much to look calm (the owner, 2026-11-29).
 */

const TAU = Math.PI * 2;

/** 1 at 0, falling smoothly to almost nothing by ±3: the attenuation curve of Siri's wave. */
export function bell(x: number, sharpness = 4): number {
  return (sharpness / (sharpness + x * x)) ** sharpness;
}

export interface Bump {
  /** How tall it stands now, 0 to `max`. */
  amplitude: number;
  max: number;
  /** Where it sits, in bump units from the middle. */
  offset: number;
  /** How wide it spreads. */
  width: number;
  /** How fast its ripple moves, relative to the others. */
  speed: number;
  phase: number;
  direction: 1 | -1;
  /** Seconds left before it starts to fade. */
  life: number;
}

const between = (random: () => number, low: number, high: number) => low + (high - low) * random();

export function spawnBump(random: () => number): Bump {
  return {
    amplitude: 0,
    max: between(random, 0.35, 1),
    offset: between(random, -3, 3),
    width: between(random, 1, 3),
    speed: between(random, 0.5, 1),
    phase: between(random, 0, TAU),
    direction: random() < 0.5 ? -1 : 1,
    life: between(random, 1.2, 3.6),
  };
}

/** A colour's bumps when it starts: two to four. */
export function spawnBumps(random: () => number): Bump[] {
  return Array.from({ length: 2 + Math.floor(random() * 3) }, () => spawnBump(random));
}

/** Units of height a bump gains or loses each second as it comes and goes. */
const SWELL = 1.1;

/**
 * Moves the bumps on by `seconds`: each grows while it lives, then fades; a
 * faded one is replaced by a new one somewhere else, so the wave never repeats
 * and never empties. `pace` is how fast the ripples move, in radians a second.
 */
export function advance(bumps: Bump[], seconds: number, pace: number, random: () => number) {
  bumps.forEach((bump, index) => {
    bump.life -= seconds;
    const swell = (bump.life > 0 ? SWELL : -SWELL) * seconds;
    bump.amplitude = Math.min(bump.max, Math.max(0, bump.amplitude + swell));
    bump.phase = (bump.phase + pace * bump.speed * seconds) % TAU;
    if (bump.life <= 0 && bump.amplitude === 0) bumps[index] = spawnBump(random);
  });
}

/** How far the line runs each way from the middle, in bump units. */
const SPAN = 18;

/**
 * The height at `u` (−1 at the left, 1 at the right): the bumps' ripples, each
 * kept to its own neighbourhood by a bell, under one wide bell that brings both
 * ends down to the line. 0 to about 1.
 */
export function heightAt(bumps: readonly Bump[], u: number): number {
  const at = u * SPAN;
  let sum = 0;
  for (const bump of bumps) {
    const x = at / bump.width - bump.offset;
    sum += Math.abs(bump.amplitude * Math.sin(bump.direction * x - bump.phase) * bell(x));
  }
  return Math.min(1, (sum / Math.max(1, bumps.length)) * 2.2) * bell(u * 1.8);
}

/** The thin strands of the silk style: each the same ripple, scaled and some turned over. */
export const STRANDS = [
  { scale: -0.5, alpha: 0.12, width: 1 },
  { scale: -0.17, alpha: 0.22, width: 1 },
  { scale: 0.25, alpha: 0.4, width: 1 },
  { scale: 0.5, alpha: 0.6, width: 1.25 },
  { scale: 1, alpha: 1, width: 2 },
] as const;

/** A strand's height at `u` (−1 to 1): a ripple under a flat-topped bell that is 0 at the ends. */
export function strandAt(u: number, phase: number, frequency = 6): number {
  const x = u * 2;
  const envelope = (2 / (2 + x ** 4)) ** 2;
  return envelope * Math.sin(frequency * x - phase);
}

/** Toward a target by a share of the gap: one share up, another down. */
export function ease(current: number, target: number, rise: number, fall = rise): number {
  return current + (target - current) * (target > current ? rise : fall);
}

/** The average level, 0 to 1, of an analyser's byte spectrum between two frequencies. */
export function bandLevel(spectrum: ArrayLike<number>, hzPerBin: number, from: number, to: number) {
  const first = Math.max(1, Math.floor(from / hzPerBin));
  const last = Math.min(spectrum.length, Math.max(first + 1, Math.ceil(to / hzPerBin)));
  let sum = 0;
  for (let bin = first; bin < last; bin += 1) sum += spectrum[bin] ?? 0;
  return last > first ? sum / (last - first) / 255 : 0;
}

/** The three voices each colour follows: the bass, the middle (the voice), the highs. */
export const BANDS = [
  [40, 250],
  [250, 2000],
  [2000, 8000],
] as const;
