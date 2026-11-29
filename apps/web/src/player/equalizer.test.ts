import { describe, expect, it } from 'vitest';
import {
  EQ_BANDS,
  EQ_PRESETS,
  FLAT_GAINS,
  headroomFor,
  logFrequencies,
  presetOf,
  responseAt,
} from './equalizer';

const lift = (index: number, db: number) => EQ_BANDS.map((_, at) => (at === index ? db : 0));

describe('equalizer response', () => {
  it('is flat when every band is at zero', () => {
    for (const frequency of [30, 440, 9000]) {
      expect(responseAt(frequency, FLAT_GAINS, 0)).toBeCloseTo(0, 6);
    }
  });

  it('peaks at a lifted band and fades an octave and more away', () => {
    const gains = lift(5, 6);
    expect(responseAt(1000, gains, 0)).toBeCloseTo(6, 1);
    expect(responseAt(250, gains, 0)).toBeLessThan(1);
    expect(responseAt(4000, gains, 0)).toBeLessThan(1);
  });

  it('shelves the ends: a bass lift holds all the way down', () => {
    const gains = lift(0, 6);
    // A shelf is at half its gain at its corner and near all of it below.
    expect(responseAt(32, gains, 0)).toBeCloseTo(3, 0);
    expect(responseAt(20, gains, 0)).toBeGreaterThan(5);
    expect(responseAt(1000, gains, 0)).toBeLessThan(0.5);
    const top = lift(9, -6);
    expect(responseAt(19_000, top, 0)).toBeLessThan(-5);
  });

  it('adds the preamp everywhere', () => {
    expect(responseAt(500, FLAT_GAINS, -3)).toBeCloseTo(-3, 6);
  });
});

describe('equalizer helpers', () => {
  it('gives room for boosts, none for cuts', () => {
    expect(headroomFor([6, 0, 0])).toBe(-3.5);
    expect(headroomFor([-4, -2])).toBe(-0);
  });

  it('recognises a preset curve and nothing else', () => {
    const rock = EQ_PRESETS.find((preset) => preset.id === 'rock');
    expect(rock && presetOf(rock.gains)?.id).toBe('rock');
    expect(presetOf(lift(3, 1))).toBeNull();
  });

  it('spreads frequencies over the audible range', () => {
    const points = logFrequencies(5);
    expect(points[0]).toBeCloseTo(20);
    expect(points.at(-1)).toBeCloseTo(20_000);
    expect(points[2]).toBeCloseTo(632.5, 0);
  });

  it('has a gain for every band in every preset', () => {
    for (const preset of EQ_PRESETS) expect(preset.gains).toHaveLength(EQ_BANDS.length);
  });
});
