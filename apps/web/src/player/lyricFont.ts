/**
 * The typeface lyrics are set in, the listener's choice, kept on this device.
 * The player's lyrics follow it; a lyrics widget in relax mode may follow it or
 * pick its own. Every face here has Vietnamese glyphs. Their files load only
 * when a face is first used (main.tsx registers them).
 */
import { create } from 'zustand';

export type LyricFont = 'display' | 'sans' | 'serif' | 'rounded' | 'script';

export interface LyricFace {
  value: LyricFont;
  label: string;
  family: string;
  /** The weight lines are set in: each face looks its best at a different one. */
  weight: number;
  /** A script face has small letters for its size; this evens them out. */
  sizeAdjust?: number;
}

const DISPLAY: LyricFace = {
  value: 'display',
  label: 'Hiện đại',
  family: "'Bricolage Grotesque Variable', 'Be Vietnam Pro', system-ui, sans-serif",
  weight: 700,
};

export const LYRIC_FONTS: readonly LyricFace[] = [
  DISPLAY,
  {
    value: 'sans',
    label: 'Gọn gàng',
    family: "'Be Vietnam Pro', system-ui, sans-serif",
    weight: 600,
  },
  {
    value: 'serif',
    label: 'Cổ điển',
    family: "'Lora Variable', Georgia, 'Times New Roman', serif",
    weight: 600,
  },
  {
    value: 'rounded',
    label: 'Mềm mại',
    family: "'Nunito Variable', 'Be Vietnam Pro', system-ui, sans-serif",
    weight: 800,
  },
  {
    value: 'script',
    label: 'Viết tay',
    family: "'Dancing Script Variable', cursive",
    weight: 700,
    sizeAdjust: 1.22,
  },
];

const DEFAULT: LyricFont = DISPLAY.value;

export function parseLyricFont(raw: unknown): LyricFont {
  return LYRIC_FONTS.find((face) => face.value === raw)?.value ?? DEFAULT;
}

export function lyricFace(font: LyricFont): LyricFace {
  return LYRIC_FONTS.find((face) => face.value === font) ?? DISPLAY;
}

const STORAGE_KEY = 'musify.lyricFont.v1';

function load(): LyricFont {
  try {
    return parseLyricFont(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT;
  }
}

interface LyricFontState {
  font: LyricFont;
  setFont: (font: LyricFont) => void;
}

export const useLyricFont = create<LyricFontState>((set) => ({
  font: load(),
  setFont: (font) => {
    set({ font });
    try {
      window.localStorage.setItem(STORAGE_KEY, font);
    } catch {
      // Storage blocked: the choice lasts until the page closes.
    }
  },
}));
