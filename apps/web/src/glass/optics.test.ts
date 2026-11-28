import { describe, expect, it } from 'vitest';
import {
  buildDisplacementPixels,
  buildSpecularPixels,
  displacementScale,
  refractionProfile,
  sampleRoundedRect,
  type GlassShape,
} from './optics';

const pixel = (data: Uint8ClampedArray, width: number, x: number, y: number) => {
  const i = (y * width + x) * 4;
  return [data[i], data[i + 1], data[i + 2], data[i + 3]] as const;
};

describe('refractionProfile', () => {
  it('is normalised, strongest near the rim and flat at the inner edge', () => {
    const lut = refractionProfile({ samples: 64 });
    const values = Array.from(lut);
    expect(Math.max(...values)).toBeCloseTo(1, 5);
    expect(values.indexOf(Math.max(...values))).toBeLessThan(8);
    expect(values.at(-1)).toBeLessThan(0.02);
    expect(values.every((v) => v >= 0 && Number.isFinite(v))).toBe(true);
  });
});

describe('sampleRoundedRect', () => {
  it('reports inset and an outward normal on straight edges', () => {
    const left = sampleRoundedRect(2, 50, 200, 100, 20);
    expect(left.inset).toBeCloseTo(2);
    expect([left.nx, left.ny]).toEqual([-1, 0]);

    const bottom = sampleRoundedRect(100, 97, 200, 100, 20);
    expect(bottom.inset).toBeCloseTo(3);
    expect([bottom.nx, bottom.ny]).toEqual([0, 1]);
  });

  it('uses a radial normal inside corners and flags points outside the arc', () => {
    const corner = sampleRoundedRect(10, 10, 200, 100, 20);
    expect(corner.nx).toBeCloseTo(-Math.SQRT1_2);
    expect(corner.ny).toBeCloseTo(-Math.SQRT1_2);
    expect(corner.inset).toBeCloseTo(20 - Math.hypot(10, 10));

    expect(sampleRoundedRect(1, 1, 200, 100, 20).inset).toBeLessThan(0);
  });
});

describe('buildDisplacementPixels', () => {
  const shape: GlassShape = { width: 120, height: 60, radius: 20, bezel: 16 };
  const lut = refractionProfile();
  const data = buildDisplacementPixels(shape, lut);

  it('leaves the flat interior neutral', () => {
    expect(pixel(data, shape.width, 60, 30)).toEqual([128, 128, 128, 255]);
  });

  it('pushes samples inward along each edge', () => {
    const [leftR, leftG] = pixel(data, shape.width, 1, 30);
    expect(leftR).toBeGreaterThan(200); // sample from the right (inside)
    expect(leftG).toBe(128);

    const [rightR] = pixel(data, shape.width, 118, 30);
    expect(rightR).toBeLessThan(56);

    const [topR, topG] = pixel(data, shape.width, 60, 1);
    expect(topR).toBe(128);
    expect(topG).toBeGreaterThan(200);
  });

  it('is mirror-symmetric', () => {
    for (const [x, y] of [
      [3, 12],
      [10, 30],
      [25, 4],
    ] as const) {
      const [r, g] = pixel(data, shape.width, x, y);
      const [mr, mg] = pixel(data, shape.width, shape.width - 1 - x, shape.height - 1 - y);
      expect((r ?? 0) + (mr ?? 0)).toBeGreaterThanOrEqual(255);
      expect((r ?? 0) + (mr ?? 0)).toBeLessThanOrEqual(257);
      expect((g ?? 0) + (mg ?? 0)).toBeGreaterThanOrEqual(255);
      expect((g ?? 0) + (mg ?? 0)).toBeLessThanOrEqual(257);
    }
  });

  it('stays neutral outside the rounded corners and with no bezel', () => {
    expect(pixel(data, shape.width, 0, 0)).toEqual([128, 128, 128, 255]);
    const flat = buildDisplacementPixels({ ...shape, bezel: 0 }, lut);
    expect(pixel(flat, shape.width, 1, 30)).toEqual([128, 128, 128, 255]);
  });
});

describe('displacementScale', () => {
  it('maps a full-strength channel to the requested pixel offset', () => {
    const scale = displacementScale(24);
    expect(scale * (127 / 255)).toBeCloseTo(24);
  });
});

describe('buildSpecularPixels', () => {
  const shape: GlassShape = { width: 100, height: 100, radius: 30, bezel: 14 };

  it('lights the rim facing the light more than the opposite rim, and leaves the centre clear', () => {
    const layer = buildSpecularPixels(shape, { lightAngle: 0 });
    const alpha = (x: number, y: number) => layer.data[(y * layer.width + x) * 4 + 3] ?? 0;
    expect(alpha(50, 1)).toBeGreaterThan(alpha(50, 98));
    expect(alpha(50, 98)).toBeGreaterThan(alpha(1, 50));
    expect(alpha(50, 50)).toBe(0);
  });

  it('renders at the requested density', () => {
    const layer = buildSpecularPixels(shape, { density: 2 });
    expect([layer.width, layer.height]).toEqual([200, 200]);
    expect(layer.data.length).toBe(200 * 200 * 4);
  });
});
