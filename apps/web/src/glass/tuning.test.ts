import { describe, expect, it } from 'vitest';
import { clarityBlur, parseTuning, tunedOptics, type TunedOptics } from './tuning';

const defaults: TunedOptics = {
  bezel: 20,
  refraction: 40,
  dispersion: 0.1,
  specular: 0.65,
  lightAngle: 0,
};

describe('tunedOptics', () => {
  it('gives the defaults, or what a surface asked for, when nothing is being tried', () => {
    expect(tunedOptics(defaults, {}, null)).toEqual(defaults);
    expect(tunedOptics(defaults, { bezel: 12, refraction: 16 }, null)).toMatchObject({
      bezel: 12,
      refraction: 16,
    });
  });

  it('applies a trial to every surface that did not ask for its own values', () => {
    const trial = { ...defaults, bezel: 30, specular: 1.2, lightAngle: -45 };
    expect(tunedOptics(defaults, {}, trial)).toEqual(trial);
  });

  it('scales the bezel and refraction a small control asked for', () => {
    const trial = { ...defaults, bezel: 30, refraction: 20 };
    // 1.5 times the default bezel, half the default refraction.
    expect(tunedOptics(defaults, { bezel: 12, refraction: 16 }, trial)).toMatchObject({
      bezel: 18,
      refraction: 8,
    });
  });

  it('keeps a surface’s own value when the default it is scaled from is zero', () => {
    expect(
      tunedOptics(
        { ...defaults, refraction: 0 },
        { refraction: 16 },
        { ...defaults, refraction: 50 },
      ),
    ).toMatchObject({ refraction: 16 });
  });
});

describe('clarityBlur', () => {
  it('matches the stylesheet: less blur with the lens, none when solid', () => {
    expect(clarityBlur(0, 'refract')).toBe(14);
    expect(clarityBlur(1, 'refract')).toBe(0.5);
    expect(clarityBlur(0.95, 'refract')).toBe(1.2);
    expect(clarityBlur(0.95, 'frost')).toBe(2.5);
    expect(clarityBlur(0.5, 'solid')).toBe(0);
  });
});

describe('parseTuning', () => {
  const stored = { ...defaults, frost: 5 };

  it('reads a stored trial and keeps every value inside its range', () => {
    expect(parseTuning(JSON.stringify(stored))).toEqual(stored);
    expect(parseTuning(JSON.stringify({ ...stored, bezel: 500, frost: -3 }))).toMatchObject({
      bezel: 48,
      frost: 0,
    });
  });

  it('treats a missing frost as following the clarity setting', () => {
    expect(parseTuning(JSON.stringify(defaults))?.frost).toBeNull();
  });

  it('ignores anything incomplete or malformed', () => {
    expect(parseTuning(null)).toBeNull();
    expect(parseTuning('{nope')).toBeNull();
    expect(parseTuning(JSON.stringify({ ...stored, specular: 'shiny' }))).toBeNull();
  });
});
