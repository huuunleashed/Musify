/**
 * Attaches Liquid Glass to a DOM element.
 *
 * The engine measures the element, renders a displacement map and a specular
 * layer for exactly that size and corner radius, and exposes them to CSS as
 * `--lg-filter` and `--lg-specular`. `glass.css` does the rest. It is
 * framework-agnostic; `Glass.tsx` is the React wrapper.
 */

import { scheduleContrast, watchContrast } from './contrast';
import { acquireFilter, releaseFilter } from './filters';
import { getGlassMode, subscribeGlassMode } from './mode';
import { getGlassTrial, subscribeGlassTrial, tunedOptics } from './tuning';
import {
  buildDisplacementPixels,
  buildSpecularPixels,
  displacementScale,
  refractionProfile,
  type GlassShape,
  type SurfaceProfile,
} from './optics';

export interface GlassOptics {
  /** Width of the curved rim in px. */
  bezel: number;
  /** Peak backdrop displacement at the rim in px. */
  refraction: number;
  /** Colour fringing, as a fraction of `refraction` (0 disables it). */
  dispersion: number;
  ior: number;
  profile: SurfaceProfile;
  /** Rim highlight strength. */
  specular: number;
  /** Light direction in degrees: 0 = top, negative = from the left. */
  lightAngle: number;
  /** Corner radius override in px. Defaults to the element's computed radius. */
  radius?: number;
}

/** Tuned by the owner in the Glass Lab (2026-11-28). */
export const DEFAULT_OPTICS: GlassOptics = {
  bezel: 27,
  refraction: 50,
  dispersion: 0.1,
  ior: 1.5,
  profile: 'squircle',
  specular: 0.65,
  lightAngle: 0,
};

// --- Rendered layer caches -------------------------------------------------

const CACHE_LIMIT = 96;
const mapCache = new Map<string, string>();
const specularCache = new Map<string, string>();
const lutCache = new Map<string, Float32Array>();

function remember(cache: Map<string, string>, key: string, make: () => string): string {
  const hit = cache.get(key);
  if (hit !== undefined) {
    // Refresh recency.
    cache.delete(key);
    cache.set(key, hit);
    return hit;
  }
  const value = make();
  cache.set(key, value);
  if (cache.size > CACHE_LIMIT) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  return value;
}

function toDataUrl(data: Uint8ClampedArray<ArrayBuffer>, width: number, height: number): string {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return '';
  ctx.putImageData(new ImageData(data, width, height), 0, 0);
  return canvas.toDataURL('image/png');
}

function profileFor(optics: GlassOptics): Float32Array {
  const key = `${optics.profile}:${optics.ior}`;
  let lut = lutCache.get(key);
  if (!lut) {
    lut = refractionProfile({ profile: optics.profile, ior: optics.ior });
    lutCache.set(key, lut);
  }
  return lut;
}

// --- Measuring ---------------------------------------------------------------

function resolveRadius(element: HTMLElement, width: number, height: number): number {
  const raw = getComputedStyle(element).borderTopLeftRadius;
  const value = Number.parseFloat(raw);
  if (!Number.isFinite(value)) return 0;
  return raw.trim().endsWith('%') ? (value / 100) * Math.min(width, height) : value;
}

function measure(element: HTMLElement, optics: GlassOptics): GlassShape | null {
  const width = Math.round(element.offsetWidth);
  const height = Math.round(element.offsetHeight);
  if (width < 8 || height < 8) return null;
  const limit = Math.min(width, height) / 2;
  const radius = Math.min(optics.radius ?? resolveRadius(element, width, height), limit);
  return {
    width,
    height,
    radius: Math.round(radius * 2) / 2,
    bezel: Math.min(optics.bezel, limit),
  };
}

// --- Public API --------------------------------------------------------------

export interface GlassHandle {
  update(optics: Partial<GlassOptics>): void;
  destroy(): void;
}

/** Above this many pixels the specular layer renders at 1× to keep it cheap. */
const SPECULAR_HIDPI_AREA = 500_000;
/** Minimum gap between re-renders while an element is being resized. */
const RESIZE_THROTTLE_MS = 90;

export function attachGlass(element: HTMLElement, initial: Partial<GlassOptics> = {}): GlassHandle {
  /** What this surface asked for; the optics in effect also follow a Lab trial. */
  let own: Partial<GlassOptics> = { ...initial };
  let optics: GlassOptics = tunedOptics(DEFAULT_OPTICS, own, getGlassTrial());
  let filterKey: string | null = null;
  let lastRender = 0;
  let timer: number | undefined;
  let destroyed = false;

  const render = () => {
    if (destroyed) return;
    lastRender = performance.now();
    const shape = measure(element, optics);
    if (!shape) return;

    const geometry = `${shape.width}x${shape.height}r${shape.radius}b${shape.bezel}`;
    const density =
      shape.width * shape.height > SPECULAR_HIDPI_AREA ? 1 : Math.min(window.devicePixelRatio, 2);

    const specularUrl = remember(
      specularCache,
      `${geometry}a${optics.lightAngle}s${optics.specular}d${density}`,
      () => {
        const layer = buildSpecularPixels(shape, {
          density,
          lightAngle: optics.lightAngle,
          strength: optics.specular,
        });
        return toDataUrl(layer.data, layer.width, layer.height);
      },
    );
    element.style.setProperty('--lg-specular', `url("${specularUrl}")`);

    const mode = getGlassMode();
    const refract = mode === 'refract' && optics.refraction > 0 && shape.bezel > 0;
    let nextKey: string | null = null;

    if (refract) {
      const mapKey = `${geometry}${optics.profile}i${optics.ior}`;
      nextKey = `${mapKey}p${optics.refraction}c${optics.dispersion}`;
      if (nextKey !== filterKey) {
        const id = acquireFilter(nextKey, () => ({
          mapUrl: remember(mapCache, mapKey, () =>
            toDataUrl(
              buildDisplacementPixels(shape, profileFor(optics)),
              shape.width,
              shape.height,
            ),
          ),
          width: shape.width,
          height: shape.height,
          scale: displacementScale(optics.refraction),
          dispersion: optics.dispersion,
        }));
        element.style.setProperty('--lg-filter', `url(#${id})`);
      }
      element.dataset.lgMode = 'refract';
    } else {
      element.dataset.lgMode = mode === 'solid' ? 'solid' : 'frost';
      element.style.removeProperty('--lg-filter');
    }

    if (filterKey && filterKey !== nextKey) releaseFilter(filterKey);
    filterKey = nextKey;
  };

  /** Coalesces bursts of resize notifications into at most one render per interval. */
  const schedule = () => {
    if (destroyed || timer !== undefined) return;
    const wait = Math.max(0, RESIZE_THROTTLE_MS - (performance.now() - lastRender));
    timer = window.setTimeout(() => {
      timer = undefined;
      render();
    }, wait);
  };

  const retune = () => {
    optics = tunedOptics(DEFAULT_OPTICS, own, getGlassTrial());
    render();
  };

  const observer = new ResizeObserver(() => {
    schedule();
    scheduleContrast();
  });
  observer.observe(element);
  const stopContrast = watchContrast(element);
  const unsubscribe = subscribeGlassMode(render);
  const unsubscribeTrial = subscribeGlassTrial(retune);
  render();

  return {
    update(next) {
      own = { ...own, ...next };
      retune();
    },
    destroy() {
      destroyed = true;
      observer.disconnect();
      stopContrast();
      unsubscribe();
      unsubscribeTrial();
      if (timer !== undefined) window.clearTimeout(timer);
      if (filterKey) releaseFilter(filterKey);
      filterKey = null;
      element.style.removeProperty('--lg-filter');
      element.style.removeProperty('--lg-specular');
      delete element.dataset.lgMode;
    },
  };
}
