/**
 * Which tier of the glass material is in effect, and the user settings that
 * decide it.
 *
 *   refract — backdrop bent through an SVG lens. Only Blink renders SVG
 *             filters inside `backdrop-filter`.
 *   frost   — blur, tint and specular rim without the lens (Safari, Firefox).
 *   solid   — opaque surfaces, for people who turn transparency off.
 */

export type GlassMode = 'refract' | 'frost' | 'solid';

export interface GlassSettings {
  /** `system` follows the OS "reduce transparency" preference. */
  transparency: 'system' | 'on' | 'off';
  /** Lets the user (or a low-end device profile) drop the lens but keep frost. */
  refraction: boolean;
  /** How see-through the glass is: 0 is dense, 1 is nearly clear. */
  clarity: number;
}

export interface GlassEnvironment {
  prefersReducedTransparency: boolean;
  supportsBackdropRefraction: boolean;
}

/**
 * The owner's choice (2026-11-28): glass stays transparent even when the OS
 * asks for less transparency, and nearly clear. "Theo hệ thống" remains one tap
 * away in Settings for anyone who needs it.
 */
export const DEFAULT_GLASS_SETTINGS: GlassSettings = {
  transparency: 'on',
  refraction: true,
  clarity: 0.95,
};

export function resolveGlassMode(
  settings: Pick<GlassSettings, 'transparency' | 'refraction'>,
  env: GlassEnvironment,
): GlassMode {
  const transparent =
    settings.transparency === 'on' ||
    (settings.transparency === 'system' && !env.prefersReducedTransparency);
  if (!transparent) return 'solid';
  return settings.refraction && env.supportsBackdropRefraction ? 'refract' : 'frost';
}

export function parseGlassSettings(raw: string | null): GlassSettings {
  if (!raw) return DEFAULT_GLASS_SETTINGS;
  try {
    const value = JSON.parse(raw) as Partial<Record<keyof GlassSettings, unknown>>;
    const transparency =
      value.transparency === 'on' || value.transparency === 'off' || value.transparency === 'system'
        ? value.transparency
        : DEFAULT_GLASS_SETTINGS.transparency;
    const refraction =
      typeof value.refraction === 'boolean' ? value.refraction : DEFAULT_GLASS_SETTINGS.refraction;
    const clarity =
      typeof value.clarity === 'number' && Number.isFinite(value.clarity)
        ? Math.min(1, Math.max(0, value.clarity))
        : DEFAULT_GLASS_SETTINGS.clarity;
    return { transparency, refraction, clarity };
  } catch {
    return DEFAULT_GLASS_SETTINGS;
  }
}

// --- Browser bindings --------------------------------------------------------

const STORAGE_KEY = 'musify.glass';
const REDUCED_TRANSPARENCY = '(prefers-reduced-transparency: reduce)';

function detectBackdropRefraction(): boolean {
  if (typeof CSS === 'undefined' || !CSS.supports('backdrop-filter', 'blur(1px)')) return false;
  const ua = navigator.userAgent;
  // Every browser on iOS is WebKit, whatever its UA string claims.
  const isIOS =
    /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
  return !isIOS && /Chrome\/|Chromium\//.test(ua);
}

function readEnvironment(): GlassEnvironment {
  return {
    prefersReducedTransparency: window.matchMedia(REDUCED_TRANSPARENCY).matches,
    supportsBackdropRefraction: detectBackdropRefraction(),
  };
}

function readStoredSettings(): GlassSettings {
  try {
    return parseGlassSettings(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_GLASS_SETTINGS; // storage blocked
  }
}

let settings: GlassSettings | null = null;
let mode: GlassMode | null = null;
const listeners = new Set<(mode: GlassMode) => void>();
const settingsListeners = new Set<() => void>();

function recompute(): void {
  const next = resolveGlassMode(getGlassSettings(), readEnvironment());
  if (next === mode) return;
  mode = next;
  for (const listener of listeners) listener(next);
}

/** The stylesheet derives tint, blur and backdrop brightness from this one number. */
function applyClarity(clarity: number): void {
  document.documentElement.style.setProperty('--lg-clarity', String(clarity));
}

export function getGlassSettings(): GlassSettings {
  if (settings === null) {
    settings = readStoredSettings();
    applyClarity(settings.clarity);
  }
  return settings;
}

export function getGlassMode(): GlassMode {
  if (mode === null) {
    mode = resolveGlassMode(getGlassSettings(), readEnvironment());
    window.matchMedia(REDUCED_TRANSPARENCY).addEventListener('change', recompute);
  }
  return mode;
}

export function updateGlassSettings(patch: Partial<GlassSettings>): GlassSettings {
  settings = { ...getGlassSettings(), ...patch };
  applyClarity(settings.clarity);
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Storage blocked: the choice lasts for this page only.
  }
  for (const listener of settingsListeners) listener();
  recompute();
  return settings;
}

/** Calls `listener` whenever the effective mode changes. Returns an unsubscribe. */
export function subscribeGlassMode(listener: (mode: GlassMode) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Calls `listener` whenever the stored settings change. Returns an unsubscribe. */
export function subscribeGlassSettings(listener: () => void): () => void {
  settingsListeners.add(listener);
  return () => settingsListeners.delete(listener);
}
