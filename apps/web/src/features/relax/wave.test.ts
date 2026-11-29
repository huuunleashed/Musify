import { describe, expect, it } from 'vitest';
import {
  advance,
  bandLevel,
  bell,
  ease,
  heightAt,
  spawnBump,
  spawnBumps,
  strandAt,
  type Bump,
} from './wave';

/** A repeatable stand-in for Math.random. */
function seeded(seed = 7) {
  let state = seed;
  return () => {
    state = (state * 16807) % 2147483647;
    return (state - 1) / 2147483646;
  };
}

const grown = (random: () => number): Bump[] =>
  spawnBumps(random).map((bump) => ({ ...bump, amplitude: bump.max }));

describe('the relax-mode wave', () => {
  it('has a bell that is 1 in the middle and almost nothing by the ends', () => {
    expect(bell(0)).toBe(1);
    expect(bell(1)).toBeCloseTo(bell(-1));
    expect(bell(3)).toBeLessThan(0.01);
  });

  it('is straight at both ends, whatever the bumps', () => {
    const random = seeded();
    for (let round = 0; round < 20; round += 1) {
      const bumps = grown(random);
      expect(heightAt(bumps, -1)).toBeLessThan(0.07);
      expect(heightAt(bumps, 1)).toBeLessThan(0.07);
      for (let u = -1; u <= 1; u += 0.05) {
        expect(heightAt(bumps, u)).toBeGreaterThanOrEqual(0);
        expect(heightAt(bumps, u)).toBeLessThanOrEqual(1);
      }
    }
  });

  it('is flat until its bumps swell in', () => {
    const bumps = spawnBumps(seeded(3));
    expect(heightAt(bumps, 0)).toBe(0);
    advance(bumps, 0.3, 4, seeded(3));
    expect(bumps.every((bump) => bump.amplitude > 0)).toBe(true);
  });

  it('changes only a little from one frame to the next', () => {
    const random = seeded(11);
    const bumps = grown(random);
    const before = Array.from({ length: 41 }, (_, index) => heightAt(bumps, index / 20 - 1));
    advance(bumps, 1 / 60, 6, random);
    const after = Array.from({ length: 41 }, (_, index) => heightAt(bumps, index / 20 - 1));
    const change = before.reduce(
      (sum, value, index) => sum + Math.abs(value - (after[index] ?? 0)),
      0,
    );
    const size = before.reduce((sum, value) => sum + value, 0);
    expect(change / size).toBeLessThan(0.12);
  });

  it('fades a bump at the end of its life and puts a new one in its place', () => {
    const random = seeded(5);
    const bump = { ...spawnBump(random), amplitude: 0.05, life: 0.01 };
    const bumps = [bump];
    advance(bumps, 0.2, 4, random);
    expect(bumps[0]).not.toBe(bump);
    expect(bumps[0]?.amplitude).toBe(0);
  });

  it('draws silk strands that rest at the ends', () => {
    expect(Math.abs(strandAt(-1, 0.7))).toBeLessThan(0.02);
    expect(Math.abs(strandAt(1, 2.1))).toBeLessThan(0.02);
    expect(Math.abs(strandAt(0.05, Math.PI / 2 + 0.6))).toBeGreaterThan(0.5);
  });

  it('reads a band of the spectrum as 0 to 1', () => {
    const spectrum = Uint8Array.from({ length: 1024 }, (_, bin) => (bin < 20 ? 255 : 0));
    expect(bandLevel(spectrum, 23.4, 40, 250)).toBeCloseTo(1);
    expect(bandLevel(spectrum, 23.4, 2000, 8000)).toBe(0);
  });

  it('eases faster up than down when asked', () => {
    expect(ease(0, 1, 0.5)).toBe(0.5);
    expect(ease(0, 1, 0.4, 0.1)).toBeGreaterThan(1 - ease(1, 0, 0.4, 0.1));
  });
});
