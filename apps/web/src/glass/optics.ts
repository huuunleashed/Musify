/**
 * Liquid Glass optics — pure math, no DOM.
 *
 * A glass element is modelled as a slab with a curved bezel around its rim.
 * For every pixel we know how far it sits from the rim and which way the rim
 * faces. A ray looking straight down through the bezel meets a tilted surface,
 * bends by Snell's law, and lands on the backdrop some distance away. That
 * landing offset is what the displacement map stores.
 */

export type SurfaceProfile = 'squircle' | 'circle';

/** Bezel height: t = 0 at the rim, t = 1 where the bezel meets the flat top. */
const PROFILES: Record<SurfaceProfile, (t: number) => number> = {
  // Superellipse — steep at the rim with a long flat shoulder.
  squircle: (t) => Math.pow(1 - Math.pow(1 - t, 4), 0.25),
  // Circular arc — rounder, more like a water droplet.
  circle: (t) => Math.sqrt(1 - (1 - t) * (1 - t)),
};

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

export interface RefractionProfileOptions {
  profile?: SurfaceProfile;
  /** Index of refraction. Glass ≈ 1.5, water ≈ 1.33. */
  ior?: number;
  samples?: number;
}

/**
 * Displacement of a vertical ray at each point across the bezel, normalised so
 * the peak is 1. Index 0 is the rim, the last index is the inner edge.
 */
export function refractionProfile({
  profile = 'squircle',
  ior = 1.5,
  samples = 128,
}: RefractionProfileOptions = {}): Float32Array {
  const height = PROFILES[profile];
  const lut = new Float32Array(samples);
  const SLAB_DEPTH = 0.5; // glass under the bezel, in bezel-heights
  const dt = 1e-3;
  let peak = 0;

  for (let i = 0; i < samples; i += 1) {
    const t = (i + 0.5) / samples;
    const slope = (height(Math.min(1, t + dt)) - height(Math.max(0, t - dt))) / (2 * dt);
    const incident = Math.atan(slope);
    const refracted = Math.asin(Math.sin(incident) / ior);
    const offset = Math.tan(incident - refracted) * (SLAB_DEPTH + height(t));
    lut[i] = offset;
    if (offset > peak) peak = offset;
  }
  if (peak > 0) {
    for (let i = 0; i < samples; i += 1) lut[i] = (lut[i] ?? 0) / peak;
  }
  return lut;
}

export interface RimSample {
  /** Distance from the rim, measured inward. Negative means outside the shape. */
  inset: number;
  /** Outward unit normal of the nearest stretch of rim. */
  nx: number;
  ny: number;
}

/** Distance to the rim and rim normal for a point inside a rounded rectangle. */
export function sampleRoundedRect(
  px: number,
  py: number,
  width: number,
  height: number,
  radius: number,
  out: RimSample = { inset: 0, nx: 0, ny: 0 },
): RimSample {
  const halfW = width / 2;
  const halfH = height / 2;
  const cx = px - halfW;
  const cy = py - halfH;
  const qx = Math.abs(cx) - (halfW - radius);
  const qy = Math.abs(cy) - (halfH - radius);
  const sx = cx < 0 ? -1 : 1;
  const sy = cy < 0 ? -1 : 1;

  if (qx > 0 && qy > 0) {
    const len = Math.hypot(qx, qy) || 1;
    out.inset = radius - len;
    out.nx = (qx / len) * sx;
    out.ny = (qy / len) * sy;
  } else if (qx > qy) {
    out.inset = radius - qx;
    out.nx = sx;
    out.ny = 0;
  } else {
    out.inset = radius - qy;
    out.nx = 0;
    out.ny = sy;
  }
  return out;
}

export interface GlassShape {
  width: number;
  height: number;
  /** Corner radius in px, already clamped to half the short side. */
  radius: number;
  /** Bezel width in px, already clamped to half the short side. */
  bezel: number;
}

/**
 * RGBA displacement map for `<feDisplacementMap>`: R is the x offset, G the y
 * offset, 128 means "no movement". Offsets point inward, so the rim shows a
 * squeezed view of what sits further inside the element.
 */
export function buildDisplacementPixels(
  shape: GlassShape,
  lut: Float32Array,
): Uint8ClampedArray<ArrayBuffer> {
  const { width, height, radius, bezel } = shape;
  const data = new Uint8ClampedArray(width * height * 4);
  const sample: RimSample = { inset: 0, nx: 0, ny: 0 };
  const last = lut.length - 1;

  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      let r = 128;
      let g = 128;

      sampleRoundedRect(x + 0.5, y + 0.5, width, height, radius, sample);
      if (bezel > 0 && sample.inset >= 0 && sample.inset < bezel) {
        const index = Math.min(last, Math.floor((sample.inset / bezel) * lut.length));
        const magnitude = lut[index] ?? 0;
        r = 128 - sample.nx * magnitude * 127;
        g = 128 - sample.ny * magnitude * 127;
      }

      const i = (y * width + x) * 4;
      data[i] = r;
      data[i + 1] = g;
      data[i + 2] = 128;
      data[i + 3] = 255;
    }
  }
  return data;
}

/**
 * `scale` for `<feDisplacementMap>` so that a full-strength map channel moves
 * the backdrop by `peakPx`. A channel spans ±127/255 around neutral.
 */
export function displacementScale(peakPx: number): number {
  return (peakPx * 255) / 127;
}

export interface SpecularOptions {
  /** Pixel density the layer is rendered at. */
  density?: number;
  /** Direction the light comes from, in degrees: 0 = top, negative = from the left. */
  lightAngle?: number;
  strength?: number;
}

export interface PixelLayer {
  data: Uint8ClampedArray<ArrayBuffer>;
  width: number;
  height: number;
}

/**
 * White RGBA highlight layer: a crisp line riding the rim plus a soft glow
 * across the bezel, both weighted by how directly the rim faces the light.
 * The far side gets a weaker bounce highlight, as real glass does.
 */
export function buildSpecularPixels(
  shape: GlassShape,
  { density = 1, lightAngle = -45, strength = 1 }: SpecularOptions = {},
): PixelLayer {
  const { width, height, radius, bezel } = shape;
  const pw = Math.max(1, Math.round(width * density));
  const ph = Math.max(1, Math.round(height * density));
  const data = new Uint8ClampedArray(pw * ph * 4);
  const angle = (lightAngle * Math.PI) / 180;
  // Unit vector from the surface toward the light (screen y points down).
  const lx = Math.sin(angle);
  const ly = -Math.cos(angle);
  const sample: RimSample = { inset: 0, nx: 0, ny: 0 };
  const glowReach = Math.max(bezel, 6);
  const LINE_CENTER = 0.75;
  const LINE_SIGMA = 0.7;

  for (let y = 0; y < ph; y += 1) {
    for (let x = 0; x < pw; x += 1) {
      sampleRoundedRect((x + 0.5) / density, (y + 0.5) / density, width, height, radius, sample);
      if (sample.inset < 0 || sample.inset > glowReach) continue;

      const facing = sample.nx * lx + sample.ny * ly;
      const lit = facing > 0 ? Math.pow(facing, 1.4) : 0;
      const bounce = facing < 0 ? Math.pow(-facing, 2.6) * 0.55 : 0;

      const offset = sample.inset - LINE_CENTER;
      const line = Math.exp(-(offset * offset) / (2 * LINE_SIGMA * LINE_SIGMA));
      const glow = Math.pow(1 - sample.inset / glowReach, 3) * 0.14;
      const antialias = clamp(sample.inset * density + 0.5, 0, 1);

      const alpha =
        clamp(((0.1 + lit + bounce) * line * 0.9 + (0.2 + lit) * glow) * strength, 0, 1) *
        antialias;
      if (alpha <= 0.004) continue;

      const i = (y * pw + x) * 4;
      data[i] = 255;
      data[i + 1] = 255;
      data[i + 2] = 255;
      data[i + 3] = alpha * 255;
    }
  }
  return { data, width: pw, height: ph };
}
