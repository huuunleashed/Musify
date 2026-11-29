import { describe, expect, it } from 'vitest';
import { nearestSleepIndex, remainingClock, minutesLabel, SLEEP_MINUTES } from './sleep';
import { amplitudeFor, DEFAULT_VOLUME, levelFor } from './volume';

describe('volume curve', () => {
  it('is quieter in the middle than a straight line', () => {
    expect(amplitudeFor(0.5)).toBeCloseTo(0.25);
    expect(amplitudeFor(1)).toBe(1);
    expect(amplitudeFor(0)).toBe(0);
  });

  it('round-trips and clamps', () => {
    expect(levelFor(amplitudeFor(0.37))).toBeCloseTo(0.37);
    expect(amplitudeFor(2)).toBe(1);
    expect(amplitudeFor(Number.NaN)).toBe(0);
  });

  it('starts well below full volume', () => {
    expect(amplitudeFor(DEFAULT_VOLUME)).toBeLessThan(0.4);
  });
});

describe('sleep timer', () => {
  it('offers single minutes, then fives', () => {
    expect(SLEEP_MINUTES.slice(0, 3)).toEqual([1, 2, 3]);
    expect(SLEEP_MINUTES).toContain(45);
    expect(SLEEP_MINUTES.at(-1)).toBe(240);
  });

  it('finds the closest wheel position', () => {
    expect(SLEEP_MINUTES[nearestSleepIndex(30)]).toBe(30);
    expect(SLEEP_MINUTES[nearestSleepIndex(33)]).toBe(35);
    expect(SLEEP_MINUTES[nearestSleepIndex(999)]).toBe(240);
  });

  it('says durations and time left in words and clocks', () => {
    expect(minutesLabel(45)).toBe('45 phút');
    expect(minutesLabel(60)).toBe('1 giờ');
    expect(minutesLabel(90)).toBe('1 giờ 30 phút');
    expect(remainingClock(245_000)).toBe('4:05');
    expect(remainingClock(3_729_000)).toBe('1:02:09');
    expect(remainingClock(-5)).toBe('0:00');
  });
});
