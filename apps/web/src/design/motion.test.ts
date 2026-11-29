import { describe, expect, it } from 'vitest';
import { DEFAULT_MOTION, motionReduced, parseMotionSettings } from './motion';

describe('motion settings', () => {
  it('falls back to the defaults for anything it does not know', () => {
    expect(parseMotionSettings(null)).toEqual(DEFAULT_MOTION);
    expect(parseMotionSettings({ backdrop: 'spin', player: 42, speed: 'fast' })).toEqual(
      DEFAULT_MOTION,
    );
  });

  it('keeps valid choices and holds numbers to their range', () => {
    expect(parseMotionSettings({ player: 'pulse', speed: 9, strength: 0 })).toMatchObject({
      player: 'pulse',
      speed: 2,
      strength: 0.3,
    });
  });

  it('reduces motion when asked, or when the system asks and the setting follows it', () => {
    expect(motionReduced('on', false)).toBe(true);
    expect(motionReduced('off', true)).toBe(false);
    expect(motionReduced('system', true)).toBe(true);
    expect(motionReduced('system', false)).toBe(false);
  });
});
