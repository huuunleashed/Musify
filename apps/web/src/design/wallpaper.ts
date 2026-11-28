/**
 * The wallpaper: a picture behind the page in place of the aurora. Pure rules
 * here (settings, sizing, how much to dim a picture); the pictures that ship
 * with the app are in `wallpapers/`, and the store that loads and saves them in
 * `wallpaperStore.ts`.
 */

import type { Tone } from './theme';

/** `none` is the aurora; `custom` is the listener's own picture. */
export type WallpaperId = string;
export const NO_WALLPAPER = 'none';
export const CUSTOM_WALLPAPER = 'custom';

export interface WallpaperSettings {
  id: WallpaperId;
  /** Blur in CSS pixels. */
  blur: number;
  /**
   * How strongly the canvas colour covers the picture, 0–1, as the listener set
   * it; null until they do, and then it follows the picture and the scheme
   * (`effectiveDim`), so switching between light and dark keeps text readable.
   */
  dim: number | null;
}

export const MAX_BLUR = 24;
export const MAX_DIM = 0.9;
export const DEFAULT_WALLPAPER: WallpaperSettings = { id: NO_WALLPAPER, blur: 0, dim: null };
/** Cover for a picture whose light is not known yet. */
const FALLBACK_DIM = 0.45;
export const WALLPAPER_STORAGE_KEY = 'musify.wallpaper.v1';

/** Long edge of a picture the listener adds; enough for a 1440p screen without blur. */
export const CUSTOM_MAX_EDGE = 2560;
/** Larger files are refused before decoding; phones' own photos stay well under it. */
export const CUSTOM_MAX_BYTES = 40 * 1024 * 1024;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

export function parseWallpaperSettings(
  raw: string | null,
  known: readonly WallpaperId[],
): WallpaperSettings {
  if (!raw) return DEFAULT_WALLPAPER;
  try {
    const value = JSON.parse(raw) as Partial<Record<keyof WallpaperSettings, unknown>>;
    const id =
      typeof value.id === 'string' &&
      (value.id === NO_WALLPAPER || value.id === CUSTOM_WALLPAPER || known.includes(value.id))
        ? value.id
        : DEFAULT_WALLPAPER.id;
    const blur =
      typeof value.blur === 'number' && Number.isFinite(value.blur)
        ? Math.round(clamp(value.blur, 0, MAX_BLUR))
        : DEFAULT_WALLPAPER.blur;
    const dim =
      typeof value.dim === 'number' && Number.isFinite(value.dim)
        ? clamp(value.dim, 0, MAX_DIM)
        : null;
    return { id, blur, dim };
  } catch {
    return DEFAULT_WALLPAPER;
  }
}

/** Formats a browser can decode into a canvas. SVG is excluded: it can carry script and links. */
const ACCEPTED_TYPES = new Set([
  'image/jpeg',
  'image/jpg',
  'image/png',
  'image/webp',
  'image/gif',
  'image/avif',
]);

/** Why a file cannot be a wallpaper, in words for the listener; null when it can. */
export function refuseFile(type: string, bytes: number): string | null {
  if (!ACCEPTED_TYPES.has(type.toLowerCase()))
    return 'Chỉ dùng được ảnh JPG, PNG, WebP, GIF hoặc AVIF.';
  if (bytes > CUSTOM_MAX_BYTES) return 'Ảnh này lớn quá (tối đa 40 MB).';
  return null;
}

/** The size to draw a picture at so its long edge is at most `maxEdge`; never enlarged. */
export function fitWithin(
  width: number,
  height: number,
  maxEdge: number,
): { width: number; height: number } {
  const scale = Math.min(1, maxEdge / Math.max(width, height, 1));
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

export interface ImageLight {
  /** Mean relative luminance, 0 (black) to 1 (white). */
  luminance: number;
  /** Standard deviation of luminance: how busy the picture is. */
  spread: number;
}

/** Brightness and busyness of a small RGBA sample of a picture. */
export function measureLight(rgba: Uint8ClampedArray): ImageLight {
  let sum = 0;
  let squares = 0;
  let count = 0;
  for (let i = 0; i + 2 < rgba.length; i += 4) {
    const value =
      (0.2126 * (rgba[i] ?? 0) + 0.7152 * (rgba[i + 1] ?? 0) + 0.0722 * (rgba[i + 2] ?? 0)) / 255;
    sum += value;
    squares += value * value;
    count += 1;
  }
  if (count === 0) return { luminance: 0.5, spread: 0 };
  const luminance = sum / count;
  return { luminance, spread: Math.sqrt(Math.max(0, squares / count - luminance * luminance)) };
}

/**
 * How much to cover a picture when the listener has not said. Text on a dark
 * scheme is light, so a bright picture needs more darkening; on a light scheme
 * it is the other way round. A busy picture gets a little more either way.
 * Once the listener moves the slider their value stands; nothing enforces a floor.
 */
export function suggestedDim(light: ImageLight, tone: Tone): number {
  const against = tone === 'dark' ? light.luminance : 1 - light.luminance;
  const dim = 0.3 + 0.5 * against + 0.4 * light.spread;
  return Math.round(clamp(dim, 0.2, 0.8) * 20) / 20;
}

/** The cover actually drawn: the listener's, or the suggestion for this picture and scheme. */
export function effectiveDim(dim: number | null, light: ImageLight | null, tone: Tone): number {
  if (dim !== null) return dim;
  return light ? suggestedDim(light, tone) : FALLBACK_DIM;
}
