/**
 * Trying out different optics on every glass surface at once, from the Glass
 * Lab. A trial lasts for the browser tab (sessionStorage); the defaults in
 * `engine.ts` are what everyone gets.
 *
 * Surfaces that set their own bezel or refraction (small controls use less
 * than panels do) follow a trial in proportion, so the whole app previews it.
 */

import type { GlassMode } from './mode';

export interface GlassTuning {
  bezel: number;
  refraction: number;
  dispersion: number;
  specular: number;
  lightAngle: number;
  /** Blur in px for every surface; `null` leaves it to the clarity setting. */
  frost: number | null;
}

export type TunedOptics = Omit<GlassTuning, 'frost'>;

export const TUNING_LIMITS: Record<keyof TunedOptics | 'frost', { min: number; max: number }> = {
  bezel: { min: 0, max: 48 },
  refraction: { min: 0, max: 80 },
  dispersion: { min: 0, max: 0.5 },
  specular: { min: 0, max: 1.6 },
  lightAngle: { min: -180, max: 180 },
  frost: { min: 0, max: 30 },
};

/**
 * The optics a surface gets. `own` is what the surface asked for; `trial` is
 * the tuning in progress, if any; `defaults` the shipped values. A surface's
 * own bezel and refraction are scaled by how far the trial is from the
 * defaults; anything else in the trial applies as it is.
 */
export function tunedOptics<T extends TunedOptics>(
  defaults: T,
  own: Partial<T>,
  trial: Partial<TunedOptics> | null,
): T {
  const base: T = { ...defaults, ...(trial ?? {}) };
  const scaled = (key: 'bezel' | 'refraction'): number => {
    const asked = own[key];
    if (asked === undefined) return base[key];
    const reference = defaults[key];
    return reference > 0 ? Math.round(asked * (base[key] / reference) * 10) / 10 : asked;
  };
  return { ...base, ...own, bezel: scaled('bezel'), refraction: scaled('refraction') };
}

/**
 * The blur in px that a regular surface gets from the clarity setting alone.
 * Must match `--lg-frost` and `--lg-frost-solo` in `glass.css`: with the lens,
 * the bend hides detail and less blur is needed.
 */
export function clarityBlur(clarity: number, mode: GlassMode): number {
  if (mode === 'solid') return 0;
  const blur = mode === 'refract' ? 14 - 13.5 * clarity : 30 - 29 * clarity;
  return Math.round(blur * 10) / 10;
}

/** A stored trial, or null if there is none or it is not usable. */
export function parseTuning(raw: string | null): GlassTuning | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as Partial<Record<keyof GlassTuning, unknown>>;
    const read = (key: keyof TunedOptics): number | null => {
      const n = value[key];
      if (typeof n !== 'number' || !Number.isFinite(n)) return null;
      const { min, max } = TUNING_LIMITS[key];
      return Math.min(max, Math.max(min, n));
    };
    const bezel = read('bezel');
    const refraction = read('refraction');
    const dispersion = read('dispersion');
    const specular = read('specular');
    const lightAngle = read('lightAngle');
    if (
      bezel === null ||
      refraction === null ||
      dispersion === null ||
      specular === null ||
      lightAngle === null
    ) {
      return null;
    }
    const frost =
      typeof value.frost === 'number' && Number.isFinite(value.frost)
        ? Math.min(TUNING_LIMITS.frost.max, Math.max(TUNING_LIMITS.frost.min, value.frost))
        : null;
    return { bezel, refraction, dispersion, specular, lightAngle, frost };
  } catch {
    return null;
  }
}

// --- Browser bindings --------------------------------------------------------

const STORAGE_KEY = 'musify.glass.trial';

let trial: GlassTuning | null | undefined;
const listeners = new Set<() => void>();

/** The stylesheet reads this, when set, instead of the blur clarity gives. */
function applyFrost(frost: number | null): void {
  const root = document.documentElement.style;
  if (frost === null) root.removeProperty('--lg-frost-fixed');
  else root.setProperty('--lg-frost-fixed', `${frost}px`);
}

export function getGlassTrial(): GlassTuning | null {
  if (trial === undefined) {
    try {
      trial = parseTuning(window.sessionStorage.getItem(STORAGE_KEY));
    } catch {
      trial = null; // storage blocked
    }
    applyFrost(trial?.frost ?? null);
  }
  return trial;
}

/** Starts, changes or (with null) ends the trial for this tab. */
export function setGlassTrial(next: GlassTuning | null): void {
  trial = next;
  applyFrost(next?.frost ?? null);
  try {
    if (next) window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    else window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    // Storage blocked: the trial lasts until the page is reloaded.
  }
  for (const listener of listeners) listener();
}

export function subscribeGlassTrial(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
