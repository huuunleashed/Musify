/**
 * Pictures that ship with the app, carried over from the old app's AI-drawn
 * set. Each has a full-size file for the backdrop and a small one for pickers.
 * Full-size files are named `wallpaper-*`: the service worker fetches those
 * only when one is shown (vite.config.ts), while the small ones are installed.
 * `light` was measured once from the picture (the same sum `measureLight` does),
 * so choosing one needs no image decoding to suggest a dim level. `focus` is
 * where to keep the subject when a narrow screen crops the picture's sides.
 */

import type { ImageLight } from '../wallpaper';
import capybara from './wallpaper-capybara-onsen.webp';
import capybaraThumb from './capybara-onsen-thumb.webp';
import cat from './wallpaper-cat-stargazing.webp';
import catThumb from './cat-stargazing-thumb.webp';
import redPanda from './wallpaper-red-panda-autumn.webp';
import redPandaThumb from './red-panda-autumn-thumb.webp';
import shiba from './wallpaper-shiba-matcha.webp';
import shibaThumb from './shiba-matcha-thumb.webp';

export interface WallpaperPreset {
  id: string;
  label: string;
  hint: string;
  src: string;
  thumb: string;
  light: ImageLight;
  focus: string;
}

export const WALLPAPER_PRESETS: readonly WallpaperPreset[] = [
  {
    id: 'capybara-onsen',
    label: 'Capybara Onsen',
    hint: 'Hoàng hôn bên suối nước nóng',
    src: capybara,
    thumb: capybaraThumb,
    light: { luminance: 0.555, spread: 0.199 },
    focus: '62% 50%',
  },
  {
    id: 'shiba-matcha',
    label: 'Shiba Matcha',
    hint: 'Ngủ trưa bên khung cửa nắng',
    src: shiba,
    thumb: shibaThumb,
    light: { luminance: 0.589, spread: 0.178 },
    focus: '52% 50%',
  },
  {
    id: 'cat-stargazing',
    label: 'Mèo ngắm sao',
    hint: 'Đêm trăng trên ban công',
    src: cat,
    thumb: catThumb,
    light: { luminance: 0.239, spread: 0.115 },
    focus: '32% 50%',
  },
  {
    id: 'red-panda-autumn',
    label: 'Gấu trúc đỏ',
    hint: 'Rừng thu lúc chạng vạng',
    src: redPanda,
    thumb: redPandaThumb,
    light: { luminance: 0.302, spread: 0.138 },
    focus: '38% 50%',
  },
];

export function wallpaperPreset(id: string): WallpaperPreset | undefined {
  return WALLPAPER_PRESETS.find((preset) => preset.id === id);
}
