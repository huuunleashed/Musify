/**
 * Pulls a small set of light colours out of album art for the aurora field.
 * The maths is pure (`paletteFromPixels`); the image loading sits on top.
 */

export interface Palette {
  /** Four light sources, most dominant first. */
  lights: [string, string, string, string];
  /** Dominant hue in degrees. The accent colour is derived from it per colour scheme. */
  accentHue: number;
}

const BINS = 12;
const BIN_SIZE = 360 / BINS;

function hueOf(r: number, g: number, b: number, max: number, delta: number): number {
  let hue: number;
  if (max === r) hue = ((g - b) / delta) % 6;
  else if (max === g) hue = (b - r) / delta + 2;
  else hue = (r - g) / delta + 4;
  return (hue * 60 + 360) % 360;
}

/** One light of the aurora: a hue at the field's saturation and a given lightness. */
const light = (hue: number, lightness: number, saturation = 72) =>
  `hsl(${hue.toFixed(0)} ${saturation}% ${lightness.toFixed(0)}%)`;

const wrap = (hue: number) => ((hue % 360) + 360) % 360;

const circularGap = (a: number, b: number) => {
  const gap = Math.abs(a - b) % 360;
  return gap > 180 ? 360 - gap : gap;
};

/**
 * Returns null when the image is essentially greyscale, so the caller can keep
 * the default aurora instead of inventing colour that is not in the art.
 */
export function paletteFromPixels(rgba: Uint8ClampedArray): Palette | null {
  const weight = new Float64Array(BINS);
  const sumX = new Float64Array(BINS);
  const sumY = new Float64Array(BINS);
  let colourful = 0;
  const pixels = rgba.length / 4;

  for (let i = 0; i < rgba.length; i += 4) {
    const r = (rgba[i] ?? 0) / 255;
    const g = (rgba[i + 1] ?? 0) / 255;
    const b = (rgba[i + 2] ?? 0) / 255;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const delta = max - min; // chroma
    const lightness = (max + min) / 2;
    // Skip letterbox bars, blown highlights and near-greys.
    if (lightness < 0.1 || lightness > 0.94 || delta < 0.14) continue;

    const hue = hueOf(r, g, b, max, delta);
    const bin = Math.min(BINS - 1, Math.floor(hue / BIN_SIZE));
    const radians = (hue * Math.PI) / 180;
    weight[bin] = (weight[bin] ?? 0) + delta;
    sumX[bin] = (sumX[bin] ?? 0) + Math.cos(radians) * delta;
    sumY[bin] = (sumY[bin] ?? 0) + Math.sin(radians) * delta;
    colourful += 1;
  }

  if (pixels === 0 || colourful / pixels < 0.04) return null;

  const ranked = Array.from({ length: BINS }, (_, bin) => ({
    weight: weight[bin] ?? 0,
    hue: ((Math.atan2(sumY[bin] ?? 0, sumX[bin] ?? 0) * 180) / Math.PI + 360) % 360,
  }))
    .filter((entry) => entry.weight > 0)
    .sort((a, b) => b.weight - a.weight);

  const primary = ranked[0];
  if (!primary) return null;

  const hues = [primary.hue];
  for (const entry of ranked.slice(1)) {
    if (hues.length === 4) break;
    if (entry.weight < primary.weight * 0.08) break;
    if (hues.every((hue) => circularGap(hue, entry.hue) >= 40)) hues.push(entry.hue);
  }
  // Art with one or two hues: fill the rest with neighbours of the dominant
  // hue so the field stays in the artwork's family.
  for (const shift of [32, -38, 64]) {
    if (hues.length === 4) break;
    hues.push((primary.hue + shift + 360) % 360);
  }

  const [h1 = 0, h2 = 0, h3 = 0, h4 = 0] = hues;
  return {
    lights: [light(h1, 54), light(h2, 50), light(h3, 52), light(h4, 48)],
    accentHue: Math.round(h1) % 360,
  };
}

/**
 * Four lights in one hue's family, for an accent the listener pinned: the hue
 * and the same neighbours the artwork rule fills in with. Low saturation gives a
 * near-grey field (graphite).
 */
export function paletteFromHue(hue: number, saturation = 72): Palette {
  const [h1, h2, h3, h4] = [hue, hue + 32, hue - 38, hue + 64].map(wrap) as [
    number,
    number,
    number,
    number,
  ];
  return {
    lights: [
      light(h1, 54, saturation),
      light(h2, 50, saturation),
      light(h3, 52, saturation),
      light(h4, 48, saturation),
    ],
    accentHue: Math.round(h1) % 360,
  };
}

const SAMPLE_SIZE = 32;
const cache = new Map<string, Promise<Palette | null>>();

async function extract(url: string): Promise<Palette | null> {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.referrerPolicy = 'no-referrer'; // see design/Artwork.tsx
  image.decoding = 'async';
  image.src = url;
  try {
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = SAMPLE_SIZE;
    canvas.height = SAMPLE_SIZE;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(image, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
    return paletteFromPixels(ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE).data);
  } catch {
    // Failed to load, or the host sent no CORS headers so the pixels are off limits.
    return null;
  }
}

export function loadPalette(url: string): Promise<Palette | null> {
  let pending = cache.get(url);
  if (!pending) {
    pending = extract(url);
    cache.set(url, pending);
  }
  return pending;
}

/**
 * Two sets of colours. `field` lights the page and gives the accent its hue; it
 * follows the artwork unless an accent is pinned. `art` always follows the
 * artwork, for the views that are about the track (the Now Playing sheet).
 */
const LAYERS = {
  field: { lights: ['--aurora-1', '--aurora-2', '--aurora-3', '--aurora-4'], hue: '--aurora-hue' },
  art: { lights: ['--art-1', '--art-2', '--art-3', '--art-4'], hue: '--art-hue' },
} as const;
export type PaletteLayer = keyof typeof LAYERS;

/** Writes a palette to one layer's custom properties; null restores the defaults. */
export function applyPalette(palette: Palette | null, layer: PaletteLayer): void {
  const style = document.documentElement.style;
  const { lights, hue } = LAYERS[layer];
  lights.forEach((name, index) => {
    const value = palette?.lights[index];
    if (value) style.setProperty(name, value);
    else style.removeProperty(name);
  });
  if (palette) style.setProperty(hue, String(palette.accentHue));
  else style.removeProperty(hue);
}
