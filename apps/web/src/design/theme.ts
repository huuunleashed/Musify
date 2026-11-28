/**
 * Appearance settings: colour scheme, accent and how strong the aurora is.
 *
 * The pure part (parsing, resolving) is tested; the rest writes the result to
 * `<html>` as data attributes that `themes.css` keys off. `index.html` applies
 * the stored scheme before the first paint so there is no flash.
 */

import { create } from 'zustand';
import { applyPalette, paletteFromHue, type Palette } from '@/lib/palette';

export type Tone = 'dark' | 'light';

/**
 * Colour schemes. Each is a tone (which way the text goes) with its own canvas
 * and ink; `chrome` is the browser's colour for it (the address bar on phones,
 * the title bar of the installed app) and matches the canvas in `themes.css`.
 */
export const SCHEMES = [
  { id: 'dark', label: 'Tối', hint: 'Than chì dịu mắt', tone: 'dark', chrome: '#07080b' },
  {
    id: 'light',
    label: 'Sáng',
    hint: 'Trắng trong cho ban ngày',
    tone: 'light',
    chrome: '#f4f5f8',
  },
  { id: 'oled', label: 'OLED', hint: 'Đen tuyệt đối, đỡ tốn pin', tone: 'dark', chrome: '#000000' },
  {
    id: 'paper',
    label: 'Giấy',
    hint: 'Giấy ấm, đọc lâu không chói',
    tone: 'light',
    chrome: '#f5efe6',
  },
  {
    id: 'espresso',
    label: 'Espresso',
    hint: 'Nâu ấm cho đêm khuya',
    tone: 'dark',
    chrome: '#130d09',
  },
  {
    id: 'dusk',
    label: 'Đêm xanh',
    hint: 'Xanh xám trầm như phòng thu',
    tone: 'dark',
    chrome: '#0a1320',
  },
] as const satisfies readonly {
  id: string;
  label: string;
  hint: string;
  tone: Tone;
  chrome: string;
}[];
export type Scheme = (typeof SCHEMES)[number]['id'];
/** A scheme, or "follow the system" (dark or light from the OS). */
export type ThemeMode = 'system' | Scheme;

/**
 * `artwork` follows the playing track; the rest pin a hue. A pinned accent also
 * lights the aurora behind the page in its family of colours, so the choice is
 * seen everywhere and not only on a progress bar. Graphite is the colourless one.
 */
export const ACCENTS = [
  { id: 'artwork', label: 'Theo ảnh bìa', hue: null },
  { id: 'crimson', label: 'Đỏ thẫm', hue: 348 },
  { id: 'amber', label: 'Hổ phách', hue: 38 },
  { id: 'emerald', label: 'Lục bảo', hue: 158 },
  { id: 'teal', label: 'Xanh ngọc', hue: 188 },
  { id: 'cobalt', label: 'Xanh coban', hue: 212 },
  { id: 'indigo', label: 'Chàm', hue: 242 },
  { id: 'rose', label: 'Hồng', hue: 328 },
  { id: 'graphite', label: 'Than chì', hue: 240 },
] as const satisfies readonly { id: string; label: string; hue: number | null }[];
export type Accent = (typeof ACCENTS)[number]['id'];

export const AURORA_LEVELS = ['full', 'subtle', 'off'] as const;
export type AuroraLevel = (typeof AURORA_LEVELS)[number];

export interface ThemeSettings {
  mode: ThemeMode;
  accent: Accent;
  aurora: AuroraLevel;
}

export const DEFAULT_THEME: ThemeSettings = { mode: 'dark', accent: 'artwork', aurora: 'full' };
export const THEME_STORAGE_KEY = 'musify.theme.v1';

/** How much colour graphite's lights keep: enough to not look dead, not enough to read as a hue. */
const GRAPHITE_SATURATION = 7;

export function schemeInfo(scheme: Scheme): (typeof SCHEMES)[number] {
  return SCHEMES.find((item) => item.id === scheme) ?? SCHEMES[0];
}

export function toneOf(scheme: Scheme): Tone {
  return schemeInfo(scheme).tone;
}

export function resolveScheme(mode: ThemeMode, prefersLight: boolean): Scheme {
  if (mode === 'system') return prefersLight ? 'light' : 'dark';
  return mode;
}

/** The pinned hue of an accent, or null when it follows the artwork. */
export function accentHue(accent: Accent): number | null {
  return ACCENTS.find((item) => item.id === accent)?.hue ?? null;
}

/** The aurora lights for a pinned accent; null when the artwork decides. */
export function accentPalette(accent: Accent): Palette | null {
  const hue = accentHue(accent);
  if (hue === null) return null;
  return paletteFromHue(hue, accent === 'graphite' ? GRAPHITE_SATURATION : undefined);
}

function isMode(value: unknown): value is ThemeMode {
  return value === 'system' || SCHEMES.some((scheme) => scheme.id === value);
}

export function parseThemeSettings(raw: string | null): ThemeSettings {
  if (!raw) return DEFAULT_THEME;
  try {
    const value = JSON.parse(raw) as Partial<Record<keyof ThemeSettings, unknown>>;
    return {
      mode: isMode(value.mode) ? value.mode : DEFAULT_THEME.mode,
      accent: ACCENTS.find((accent) => accent.id === value.accent)?.id ?? DEFAULT_THEME.accent,
      aurora: AURORA_LEVELS.find((level) => level === value.aurora) ?? DEFAULT_THEME.aurora,
    };
  } catch {
    return DEFAULT_THEME;
  }
}

// --- Browser bindings --------------------------------------------------------

const PREFERS_LIGHT = '(prefers-color-scheme: light)';

function load(): ThemeSettings {
  try {
    return parseThemeSettings(window.localStorage.getItem(THEME_STORAGE_KEY));
  } catch {
    return DEFAULT_THEME;
  }
}

function currentScheme(mode: ThemeMode): Scheme {
  // Without a window (tests, a server render) there is no OS preference to follow.
  const prefersLight = typeof window !== 'undefined' && window.matchMedia(PREFERS_LIGHT).matches;
  return resolveScheme(mode, prefersLight);
}

function apply(settings: ThemeSettings, scheme: Scheme): void {
  const root = document.documentElement;
  root.dataset.theme = scheme;
  root.dataset.tone = toneOf(scheme);
  root.dataset.accent = settings.accent;
  root.dataset.aurora = settings.aurora;
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', schemeInfo(scheme).chrome);
}

interface ThemeState extends ThemeSettings {
  /** The scheme on screen: the mode, with "system" resolved. */
  scheme: Scheme;
  update: (patch: Partial<ThemeSettings>) => void;
}

const initial = load();

export const useTheme = create<ThemeState>((set, get) => ({
  ...initial,
  scheme: currentScheme(initial.mode),
  update: (patch) => {
    const { mode, accent, aurora } = { ...get(), ...patch };
    const settings = { mode, accent, aurora };
    const scheme = currentScheme(mode);
    set({ ...settings, scheme });
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // Storage blocked: the choice lasts for this page only.
    }
    apply(settings, scheme);
  },
}));

/** Runs a change to the registered colour properties without their cross-fade. */
function withoutTransition(change: () => void): void {
  const root = document.documentElement;
  root.style.setProperty('transition', 'none');
  change();
  // Reading a computed value applies the change before the transition comes back.
  void getComputedStyle(root).getPropertyValue('--aurora-hue');
  root.style.removeProperty('transition');
}

/** Call once at startup. Keeps "follow the system" in step with the OS. */
export function initTheme(): void {
  const { mode, accent, aurora, scheme } = useTheme.getState();
  apply({ mode, accent, aurora }, scheme);
  // A pinned accent is known now; light the page in it from the first frame
  // instead of fading over from the default colours.
  const pinned = accentPalette(accent);
  if (pinned) withoutTransition(() => applyPalette(pinned, 'field'));

  window.matchMedia(PREFERS_LIGHT).addEventListener('change', () => {
    const state = useTheme.getState();
    const next = currentScheme(state.mode);
    useTheme.setState({ scheme: next });
    apply({ mode: state.mode, accent: state.accent, aurora: state.aurora }, next);
  });
}
