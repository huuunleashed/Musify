import { describe, expect, it } from 'vitest';
import {
  DEFAULT_WALLPAPER,
  MAX_BLUR,
  MAX_DIM,
  fitWithin,
  effectiveDim,
  measureLight,
  parseWallpaperSettings,
  refuseFile,
  suggestedDim,
} from './wallpaper';

const KNOWN = ['capybara-onsen', 'cat-stargazing'];

describe('parseWallpaperSettings', () => {
  it('falls back to the aurora for missing or broken storage', () => {
    expect(parseWallpaperSettings(null, KNOWN)).toEqual(DEFAULT_WALLPAPER);
    expect(parseWallpaperSettings('{', KNOWN)).toEqual(DEFAULT_WALLPAPER);
  });

  it("keeps known pictures and the listener's own", () => {
    expect(parseWallpaperSettings('{"id":"cat-stargazing","blur":6,"dim":0.5}', KNOWN)).toEqual({
      id: 'cat-stargazing',
      blur: 6,
      dim: 0.5,
    });
    expect(parseWallpaperSettings('{"id":"custom"}', KNOWN)).toEqual({
      id: 'custom',
      blur: 0,
      dim: null,
    });
  });

  it('drops pictures that no longer ship and clamps the numbers', () => {
    expect(parseWallpaperSettings('{"id":"gone","blur":99,"dim":-1}', KNOWN)).toEqual({
      id: 'none',
      blur: MAX_BLUR,
      dim: 0,
    });
    expect(parseWallpaperSettings('{"dim":3}', KNOWN).dim).toBe(MAX_DIM);
  });
});

describe('refuseFile', () => {
  it('takes common photo formats and refuses SVG and other files', () => {
    expect(refuseFile('image/jpeg', 1000)).toBeNull();
    expect(refuseFile('image/WEBP', 1000)).toBeNull();
    expect(refuseFile('image/svg+xml', 1000)).not.toBeNull();
    expect(refuseFile('application/pdf', 1000)).not.toBeNull();
    expect(refuseFile('', 1000)).not.toBeNull();
  });

  it('refuses very large files', () => {
    expect(refuseFile('image/png', 41 * 1024 * 1024)).not.toBeNull();
  });
});

describe('fitWithin', () => {
  it('shrinks the long edge to the limit and keeps the shape', () => {
    expect(fitWithin(4000, 3000, 2560)).toEqual({ width: 2560, height: 1920 });
    expect(fitWithin(1080, 2400, 2560)).toEqual({ width: 1080, height: 2400 });
    expect(fitWithin(3000, 6000, 2560)).toEqual({ width: 1280, height: 2560 });
  });

  it('never returns an empty size', () => {
    expect(fitWithin(0, 0, 2560)).toEqual({ width: 1, height: 1 });
  });
});

describe('measureLight', () => {
  const pixels = (...values: number[]) =>
    new Uint8ClampedArray(values.flatMap((value) => [value, value, value, 255]));

  it('measures brightness and how much it varies', () => {
    expect(measureLight(pixels(255, 255)).luminance).toBeCloseTo(1);
    expect(measureLight(pixels(0, 0)).luminance).toBeCloseTo(0);
    const mixed = measureLight(pixels(0, 255));
    expect(mixed.luminance).toBeCloseTo(0.5);
    expect(mixed.spread).toBeCloseTo(0.5);
  });

  it('has a neutral answer for an empty sample', () => {
    expect(measureLight(new Uint8ClampedArray(0))).toEqual({ luminance: 0.5, spread: 0 });
  });
});

describe('suggestedDim', () => {
  const bright = { luminance: 0.85, spread: 0.1 };
  const dark = { luminance: 0.15, spread: 0.1 };

  it('covers a bright picture more on a dark scheme, and a dark one more on a light scheme', () => {
    expect(suggestedDim(bright, 'dark')).toBeGreaterThan(suggestedDim(dark, 'dark'));
    expect(suggestedDim(dark, 'light')).toBeGreaterThan(suggestedDim(bright, 'light'));
  });

  it('covers a busy picture more than a calm one', () => {
    expect(suggestedDim({ luminance: 0.5, spread: 0.3 }, 'dark')).toBeGreaterThan(
      suggestedDim({ luminance: 0.5, spread: 0 }, 'dark'),
    );
  });

  it('stays in a usable range, in 5 % steps', () => {
    for (const light of [bright, dark, { luminance: 1, spread: 1 }, { luminance: 0, spread: 0 }]) {
      for (const tone of ['dark', 'light'] as const) {
        const dim = suggestedDim(light, tone);
        expect(dim).toBeGreaterThanOrEqual(0.2);
        expect(dim).toBeLessThanOrEqual(0.8);
        expect(dim * 20).toBeCloseTo(Math.round(dim * 20));
      }
    }
  });
});

describe('effectiveDim', () => {
  const dark = { luminance: 0.2, spread: 0.1 };

  it("keeps the listener's own cover whatever the scheme", () => {
    expect(effectiveDim(0.3, dark, 'dark')).toBe(0.3);
    expect(effectiveDim(0, dark, 'light')).toBe(0);
  });

  it('follows the scheme while the listener has not set one', () => {
    expect(effectiveDim(null, dark, 'light')).toBe(suggestedDim(dark, 'light'));
    expect(effectiveDim(null, dark, 'dark')).toBe(suggestedDim(dark, 'dark'));
    expect(effectiveDim(null, dark, 'light')).toBeGreaterThan(effectiveDim(null, dark, 'dark'));
  });

  it('has a middle value for a picture not measured yet', () => {
    expect(effectiveDim(null, null, 'dark')).toBe(0.45);
  });
});
