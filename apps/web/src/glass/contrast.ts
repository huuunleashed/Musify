/**
 * Text on glass that follows what is behind it.
 *
 * Glass is see-through, so whether dark or light text reads on it depends on the
 * backdrop more than on the colour scheme. Nothing in the browser reports the
 * colour behind an element, so the app tells this module what it knows: sources
 * that can answer "how light is the screen at this point?" (the page backdrop,
 * the player's colours, large artwork). For each glass surface the engine
 * watches, it samples those sources under the surface, mixes in the surface's
 * own tint (read from its computed background), and sets `data-tone` on the
 * surface when the text should be the opposite of the page's. The colour tokens
 * follow `data-tone`, so everything inside flips with it.
 *
 * Lightness here is OKLab L, 0 (black) to 1 (white).
 */

/**
 * Something on screen whose lightness is known. `bounds` is where it is (null:
 * the whole viewport), read once per pass; `sample` answers for a point given as
 * fractions (0–1) across and down those bounds, or null if it cannot tell yet.
 */
export interface LightnessSource {
  /** Higher covers lower. */
  z: number;
  bounds: () => DOMRectReadOnly | null;
  sample: (fx: number, fy: number) => number | null;
}

/** Above this the surface reads as light (dark text); below the lower bound, as dark. */
const LIGHT_ABOVE = 0.66;
const DARK_BELOW = 0.56;
const SCROLL_SETTLE_MS = 120;
const REFRESH_MS = 1500;

const sources = new Set<LightnessSource>();
const surfaces = new Set<HTMLElement>();

// --- Colour arithmetic (pure) -------------------------------------------------

const toLinear = (channel: number) =>
  channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;

/** OKLab lightness of an sRGB colour with channels 0–1. */
export function lightnessOfRgb(r: number, g: number, b: number): number {
  const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
}

const number = (token: string | undefined, percentOf = 1): number => {
  if (token === undefined || token === 'none') return 0;
  return token.endsWith('%')
    ? (Number.parseFloat(token) / 100) * percentOf
    : Number.parseFloat(token);
};

/**
 * Lightness and opacity of a CSS colour as `getComputedStyle` writes it:
 * rgb()/rgba(), color(srgb …), oklch(), oklab(). Null for anything else.
 */
export function parseColor(value: string): { lightness: number; alpha: number } | null {
  const match = /^(rgba?|color|oklch|oklab)\((.*)\)$/.exec(value.trim());
  if (!match) return null;
  const [, kind = '', body = ''] = match;
  const [channels = '', alphaPart] = body.split('/');
  let parts = channels.replace(/,/g, ' ').trim().split(/\s+/);
  let alpha = alphaPart === undefined ? 1 : number(alphaPart.trim());
  if (kind === 'rgb' || kind === 'rgba') {
    if (parts.length === 4) {
      alpha = number(parts[3]);
      parts = parts.slice(0, 3);
    }
    const [r, g, b] = parts.map((part) => number(part, 255) / 255);
    return { lightness: lightnessOfRgb(r ?? 0, g ?? 0, b ?? 0), alpha };
  }
  if (kind === 'color') {
    if (parts[0] !== 'srgb') return null;
    const [r, g, b] = parts.slice(1).map((part) => number(part));
    return { lightness: lightnessOfRgb(r ?? 0, g ?? 0, b ?? 0), alpha };
  }
  return { lightness: number(parts[0]), alpha };
}

/** The lightness of a tint laid over a backdrop. */
export function throughGlass(backdrop: number, tint: { lightness: number; alpha: number }): number {
  const alpha = Math.max(0, Math.min(1, tint.alpha));
  return tint.lightness * alpha + backdrop * (1 - alpha);
}

/** Dark or light text, with a band in between that keeps the previous choice (no flicker). */
export function toneFor(lightness: number, previous: 'dark' | 'light'): 'dark' | 'light' {
  if (lightness > LIGHT_ABOVE) return 'light';
  if (lightness < DARK_BELOW) return 'dark';
  return previous;
}

// --- Sources -------------------------------------------------------------------

/** Adds a source of backdrop lightness. Returns its removal. */
export function addLightnessSource(source: LightnessSource): () => void {
  sources.add(source);
  scheduleContrast();
  return () => {
    sources.delete(source);
    scheduleContrast();
  };
}

interface Placed {
  source: LightnessSource;
  rect: DOMRectReadOnly;
}

/** Sources where they are now, front first; those off screen are left out. */
function place(): Placed[] {
  const viewport = new DOMRect(0, 0, window.innerWidth, window.innerHeight);
  const placed: Placed[] = [];
  for (const source of sources) {
    const rect = source.bounds() ?? viewport;
    if (rect.width <= 0 || rect.height <= 0) continue;
    if (
      rect.right < 0 ||
      rect.bottom < 0 ||
      rect.left > viewport.width ||
      rect.top > viewport.height
    ) {
      continue;
    }
    placed.push({ source, rect });
  }
  return placed.sort((a, b) => b.source.z - a.source.z);
}

function lightnessAt(placed: Placed[], x: number, y: number): number | null {
  for (const { source, rect } of placed) {
    if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) continue;
    const value = source.sample((x - rect.left) / rect.width, (y - rect.top) / rect.height);
    if (value !== null) return value;
  }
  return null;
}

/** Lightness of the page canvas, from the scheme's own token. */
export function canvasLightness(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue('--canvas');
  return (
    parseColor(raw)?.lightness ?? (document.documentElement.dataset.tone === 'light' ? 0.96 : 0.13)
  );
}

const gridCache = new Map<string, Promise<Float32Array | null>>();
const GRID = 16;

/**
 * A GRID×GRID map of an image's lightness, row by row. Needs the host to allow
 * CORS (Google's image hosts and YouTube's thumbnails do); null otherwise.
 */
export function lightnessGrid(src: string): Promise<Float32Array | null> {
  const cached = gridCache.get(src);
  if (cached) return cached;
  const promise = new Promise<Float32Array | null>((resolve) => {
    const image = new Image();
    image.crossOrigin = 'anonymous';
    image.decoding = 'async';
    image.onload = () => {
      try {
        const canvas = document.createElement('canvas');
        canvas.width = GRID;
        canvas.height = GRID;
        const context = canvas.getContext('2d', { willReadFrequently: true });
        if (!context) {
          resolve(null);
          return;
        }
        context.drawImage(image, 0, 0, GRID, GRID);
        const pixels = context.getImageData(0, 0, GRID, GRID).data;
        const grid = new Float32Array(GRID * GRID);
        for (let index = 0; index < grid.length; index += 1) {
          grid[index] = lightnessOfRgb(
            (pixels[index * 4] ?? 0) / 255,
            (pixels[index * 4 + 1] ?? 0) / 255,
            (pixels[index * 4 + 2] ?? 0) / 255,
          );
        }
        resolve(grid);
      } catch {
        resolve(null);
      }
    };
    image.onerror = () => resolve(null);
    image.src = src;
  });
  gridCache.set(src, promise);
  if (gridCache.size > 200) {
    const oldest = gridCache.keys().next().value;
    if (oldest !== undefined) gridCache.delete(oldest);
  }
  return promise;
}

/** Reads a lightness grid at a fraction (0–1) across and down. */
export function gridAt(grid: Float32Array, fx: number, fy: number): number {
  const column = Math.max(0, Math.min(GRID - 1, Math.floor(fx * GRID)));
  const row = Math.max(0, Math.min(GRID - 1, Math.floor(fy * GRID)));
  return grid[row * GRID + column] ?? 0;
}

// --- Surfaces --------------------------------------------------------------------

function evaluate(surface: HTMLElement, pageTone: 'dark' | 'light', placed: Placed[]): void {
  // Tinted glass carries the accent and its own text colour; nested glass sees only
  // its parent surface; a preview with its own scheme decides for itself.
  if (surface.dataset.lgVariant === 'tinted') return;
  const parent = surface.parentElement;
  if (parent?.closest('.lg')) return;
  const scoped = parent?.closest('[data-tone]');
  if (scoped && scoped !== document.documentElement) return;

  const rect = surface.getBoundingClientRect();
  if (rect.width === 0 || rect.height === 0) return;
  let sum = 0;
  let count = 0;
  for (const fx of [0.2, 0.5, 0.8]) {
    for (const fy of [0.25, 0.75]) {
      const value = lightnessAt(placed, rect.left + rect.width * fx, rect.top + rect.height * fy);
      if (value !== null) {
        sum += value;
        count += 1;
      }
    }
  }
  if (count === 0) return;
  const tint = parseColor(getComputedStyle(surface).backgroundColor) ?? { lightness: 0, alpha: 0 };
  const seen = throughGlass(sum / count, tint);
  const previous = (surface.dataset.contrastTone as 'dark' | 'light' | undefined) ?? pageTone;
  const tone = toneFor(seen, previous);
  if (tone === pageTone) {
    if (surface.dataset.contrastTone) {
      delete surface.dataset.contrastTone;
      delete surface.dataset.tone;
    }
  } else if (surface.dataset.contrastTone !== tone) {
    surface.dataset.contrastTone = tone;
    surface.dataset.tone = tone;
  }
}

let frame = 0;
let settleTimer: number | undefined;

function evaluateAll(): void {
  frame = 0;
  const pageTone = document.documentElement.dataset.tone === 'light' ? 'light' : 'dark';
  const placed = place();
  for (const surface of surfaces) evaluate(surface, pageTone, placed);
}

/** Re-evaluates every surface on the next frame. */
export function scheduleContrast(): void {
  if (frame || surfaces.size === 0) return;
  frame = requestAnimationFrame(evaluateAll);
}

let listening = false;

function listen(): void {
  if (listening) return;
  listening = true;
  // During a scroll, once things settle: surfaces move over new backdrops.
  const onScroll = () => {
    window.clearTimeout(settleTimer);
    settleTimer = window.setTimeout(scheduleContrast, SCROLL_SETTLE_MS);
  };
  window.addEventListener('scroll', onScroll, { capture: true, passive: true });
  window.addEventListener('resize', scheduleContrast, { passive: true });
  new MutationObserver(scheduleContrast).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-tone', 'data-theme', 'data-backdrop'],
  });
  // Colours cross-fade over a second or so after a track change; catch the end of it.
  window.setInterval(() => {
    if (document.visibilityState === 'visible') scheduleContrast();
  }, REFRESH_MS);
}

/** Starts following the backdrop for one glass surface. Returns the stop. */
export function watchContrast(surface: HTMLElement): () => void {
  surfaces.add(surface);
  listen();
  scheduleContrast();
  return () => {
    surfaces.delete(surface);
    if (surface.dataset.contrastTone) {
      delete surface.dataset.contrastTone;
      delete surface.dataset.tone;
    }
  };
}
