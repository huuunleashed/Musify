import { describe, expect, it } from 'vitest';
import { paletteFromHue, paletteFromPixels } from './palette';

function pixels(...colours: [number, number, number, number][]): Uint8ClampedArray {
  const out: number[] = [];
  for (const [r, g, b, count] of colours) {
    for (let i = 0; i < count; i += 1) out.push(r, g, b, 255);
  }
  return new Uint8ClampedArray(out);
}

const hueOfCss = (value: string) => Number(/hsl\((\d+)/.exec(value)?.[1]);

describe('paletteFromPixels', () => {
  it('returns null for greyscale or letterboxed-only images', () => {
    expect(
      paletteFromPixels(pixels([0, 0, 0, 50], [128, 128, 128, 50], [250, 250, 250, 20])),
    ).toBeNull();
    expect(paletteFromPixels(new Uint8ClampedArray(0))).toBeNull();
  });

  it('leads with the dominant hue', () => {
    const palette = paletteFromPixels(pixels([220, 40, 40, 80], [40, 60, 220, 20]));
    expect(palette).not.toBeNull();
    const first = hueOfCss(palette?.lights[0] ?? '');
    expect(Math.min(first, 360 - first)).toBeLessThan(15); // red
    expect(palette?.accentHue).toBe(first);
  });

  it('keeps distinct hues from the art and always yields four lights', () => {
    const palette = paletteFromPixels(
      pixels([220, 40, 40, 60], [40, 200, 80, 40], [40, 60, 220, 30]),
    );
    const hues = (palette?.lights ?? []).map(hueOfCss);
    expect(hues).toHaveLength(4);
    expect(hues.some((hue) => hue > 100 && hue < 150)).toBe(true); // green
    expect(hues.some((hue) => hue > 210 && hue < 250)).toBe(true); // blue
  });

  it('fills a single-hue image with neighbouring hues', () => {
    const palette = paletteFromPixels(pixels([30, 90, 220, 100]));
    const hues = (palette?.lights ?? []).map(hueOfCss);
    expect(new Set(hues).size).toBe(4);
  });
});

describe('paletteFromHue', () => {
  it('builds four lights around the hue and reports it as the accent', () => {
    const palette = paletteFromHue(348);
    expect(palette.accentHue).toBe(348);
    expect(palette.lights.map(hueOfCss)).toEqual([348, 20, 310, 52]);
  });

  it('wraps hues and passes the saturation through', () => {
    const palette = paletteFromHue(-20, 7);
    expect(palette.accentHue).toBe(340);
    expect(palette.lights[0]).toBe('hsl(340 7% 54%)');
  });
});
