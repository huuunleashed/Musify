import { describe, expect, it } from 'vitest';
import { BEAT_SECONDS, imitateSpectrum, imitationReader } from './spectrum';

const BIN_HZ = 48_000 / 2048;

function at(seconds: number): Uint8Array {
  const spectrum = new Uint8Array(1024);
  imitateSpectrum(spectrum, BIN_HZ, seconds);
  return spectrum;
}

/** The average level between two frequencies, 0 to 255. */
function level(spectrum: Uint8Array, from: number, to: number): number {
  const first = Math.ceil(from / BIN_HZ);
  const last = Math.floor(to / BIN_HZ);
  let sum = 0;
  for (let bin = first; bin <= last; bin += 1) sum += spectrum[bin] ?? 0;
  return sum / (last - first + 1);
}

describe('the imitation spectrum', () => {
  it('stays in range and is loudest low down', () => {
    const spectrum = at(12.3);
    expect(Math.max(...spectrum)).toBeLessThanOrEqual(255);
    expect(level(spectrum, 60, 200)).toBeGreaterThan(level(spectrum, 4000, 8000));
    expect(new Set(spectrum).size).toBeGreaterThan(20);
  });

  it('hits the bass on the beat and the highs between beats', () => {
    // Just after a beat: on its exact multiple the remainder can round either way.
    const beat = 40 * BEAT_SECONDS + 0.01;
    const between = beat + BEAT_SECONDS / 2;
    expect(level(at(beat), 60, 200)).toBeGreaterThan(level(at(between), 60, 200) * 1.3);
    expect(level(at(between), 5000, 9000)).toBeGreaterThan(level(at(beat), 5000, 9000));
  });

  it('gives the same picture for the same moment', () => {
    expect(at(7.25)).toEqual(at(7.25));
    expect(at(7.25)).not.toEqual(at(9.5));
  });

  it('reads the clock it is given', () => {
    let now = 3;
    const reader = imitationReader(() => now);
    const first = new Uint8Array(reader.bins);
    reader.read(first);
    expect(first).toEqual(at(3));
    now = 4;
    reader.read(first);
    expect(first).toEqual(at(4));
  });
});
