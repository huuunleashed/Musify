/**
 * Looks: a scheme, an accent and a backdrop chosen together, applied in one
 * tap. They are shortcuts; every part can still be changed on its own.
 */

import type { Accent, Scheme } from '@/design/theme';
import { NO_WALLPAPER, type WallpaperId } from '@/design/wallpaper';

export interface Look {
  id: string;
  label: string;
  hint: string;
  scheme: Scheme;
  accent: Accent;
  wallpaper: WallpaperId;
}

export const LOOKS: readonly Look[] = [
  {
    id: 'aurora',
    label: 'Theo bài hát',
    hint: 'Tối, màu lấy từ ảnh bìa',
    scheme: 'dark',
    accent: 'artwork',
    wallpaper: NO_WALLPAPER,
  },
  {
    id: 'daylight',
    label: 'Ban ngày',
    hint: 'Sáng, trong, dễ đọc',
    scheme: 'light',
    accent: 'cobalt',
    wallpaper: NO_WALLPAPER,
  },
  {
    id: 'midnight',
    label: 'Nửa đêm',
    hint: 'Đen OLED, điểm đỏ thẫm',
    scheme: 'oled',
    accent: 'crimson',
    wallpaper: NO_WALLPAPER,
  },
  {
    id: 'study',
    label: 'Góc học bài',
    hint: 'Giấy ấm, không chói',
    scheme: 'paper',
    accent: 'amber',
    wallpaper: NO_WALLPAPER,
  },
  {
    id: 'onsen',
    label: 'Capybara Onsen',
    hint: 'Espresso và hoàng hôn',
    scheme: 'espresso',
    accent: 'amber',
    wallpaper: 'capybara-onsen',
  },
  {
    id: 'matcha',
    label: 'Shiba Matcha',
    hint: 'Nắng trưa, xanh trà',
    scheme: 'light',
    accent: 'emerald',
    wallpaper: 'shiba-matcha',
  },
  {
    id: 'stargazing',
    label: 'Mèo ngắm sao',
    hint: 'Đêm xanh, sắc chàm',
    scheme: 'dusk',
    accent: 'indigo',
    wallpaper: 'cat-stargazing',
  },
  {
    id: 'autumn',
    label: 'Rừng thu',
    hint: 'Gấu trúc đỏ, sắc hồng',
    scheme: 'dark',
    accent: 'rose',
    wallpaper: 'red-panda-autumn',
  },
];

export interface CurrentLook {
  /** The mode, not the resolved scheme: "follow the system" matches no look. */
  mode: string;
  accent: Accent;
  wallpaper: WallpaperId;
}

/** The look the current settings amount to, if any. */
export function activeLook(looks: readonly Look[], current: CurrentLook): Look | null {
  return (
    looks.find(
      (look) =>
        look.scheme === current.mode &&
        look.accent === current.accent &&
        look.wallpaper === current.wallpaper,
    ) ?? null
  );
}
