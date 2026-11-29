/**
 * What is kept in step with the account, and how each is read from and
 * written to the stores on this device.
 *
 * - **library**: favourites, history and playlists (not recent searches).
 * - **settings**: theme, glass transparency and clarity, and the wallpaper,
 *   unless it is the listener's own picture, which lives on one device only.
 *   Refraction stays per device: it is turned off where the lens is too slow.
 */

import { parseMotionSettings, useMotion } from '@/design/motion';
import { CUSTOM_WALLPAPER, parseWallpaperSettings } from '@/design/wallpaper';
import { useWallpaper } from '@/design/wallpaperStore';
import { WALLPAPER_PRESETS } from '@/design/wallpapers';
import { parseThemeSettings, useTheme } from '@/design/theme';
import {
  getGlassSettings,
  parseGlassSettings,
  subscribeGlassSettings,
  updateGlassSettings,
} from '@/glass/mode';
import { useLibrary } from '@/library/store';
import {
  EMPTY_SYNCED_LIBRARY,
  mergeLibrary,
  mergeSettings,
  parseSyncedLibrary,
  parseSyncedSettings,
  type SyncedLibrary,
  type SyncedSettings,
} from './merge';

export type DocKind = 'library' | 'settings';

export interface SyncDoc<T> {
  kind: DocKind;
  empty: T;
  read: () => T;
  apply: (value: T) => void;
  merge: (base: T | null, local: T, remote: T) => T;
  parse: (raw: unknown) => T;
  subscribe: (onChange: () => void) => () => void;
}

export const libraryDoc: SyncDoc<SyncedLibrary> = {
  kind: 'library',
  empty: EMPTY_SYNCED_LIBRARY,
  read: () => {
    const { favorites, history, playlists } = useLibrary.getState();
    return { favorites, history, playlists };
  },
  apply: (value) => useLibrary.getState().adoptSynced(value),
  merge: mergeLibrary,
  parse: parseSyncedLibrary,
  subscribe: (onChange) =>
    useLibrary.subscribe((state, previous) => {
      if (
        state.favorites !== previous.favorites ||
        state.history !== previous.history ||
        state.playlists !== previous.playlists
      ) {
        onChange();
      }
    }),
};

const PRESET_IDS = WALLPAPER_PRESETS.map((preset) => preset.id);

function readSettings(): SyncedSettings {
  const theme = useTheme.getState();
  const glass = getGlassSettings();
  const wallpaper = useWallpaper.getState();
  const settings: SyncedSettings = {
    'theme.mode': theme.mode,
    'theme.accent': theme.accent,
    'theme.aurora': theme.aurora,
    'glass.transparency': glass.transparency,
    'glass.clarity': glass.clarity,
  };
  const motion = useMotion.getState();
  settings['motion.backdrop'] = motion.backdrop;
  settings['motion.player'] = motion.player;
  settings['motion.speed'] = motion.speed;
  settings['motion.strength'] = motion.strength;
  if (wallpaper.id !== CUSTOM_WALLPAPER) {
    settings['wallpaper.id'] = wallpaper.id;
    settings['wallpaper.blur'] = wallpaper.blur;
    settings['wallpaper.dim'] = wallpaper.dim;
  }
  return settings;
}

/** Applies only what parses, through each store's own rules. */
function applySettings(settings: SyncedSettings): void {
  const theme = parseThemeSettings(
    JSON.stringify({
      mode: settings['theme.mode'],
      accent: settings['theme.accent'],
      aurora: settings['theme.aurora'],
    }),
  );
  const current = useTheme.getState();
  if (
    theme.mode !== current.mode ||
    theme.accent !== current.accent ||
    theme.aurora !== current.aurora
  ) {
    current.update(theme);
  }

  const glass = parseGlassSettings(
    JSON.stringify({
      ...getGlassSettings(),
      transparency: settings['glass.transparency'],
      clarity: settings['glass.clarity'],
    }),
  );
  const before = getGlassSettings();
  if (glass.transparency !== before.transparency || glass.clarity !== before.clarity) {
    updateGlassSettings({ transparency: glass.transparency, clarity: glass.clarity });
  }

  // "Reduce motion" stays with the device: it is about this screen and this person's setup.
  const motion = useMotion.getState();
  const synced = parseMotionSettings({
    ...motion,
    backdrop: settings['motion.backdrop'] ?? motion.backdrop,
    player: settings['motion.player'] ?? motion.player,
    speed: settings['motion.speed'] ?? motion.speed,
    strength: settings['motion.strength'] ?? motion.strength,
  });
  if (
    synced.backdrop !== motion.backdrop ||
    synced.player !== motion.player ||
    synced.speed !== motion.speed ||
    synced.strength !== motion.strength
  ) {
    motion.update({
      backdrop: synced.backdrop,
      player: synced.player,
      speed: synced.speed,
      strength: synced.strength,
    });
  }

  const store = useWallpaper.getState();
  if (store.id === CUSTOM_WALLPAPER || settings['wallpaper.id'] === undefined) return;
  const wallpaper = parseWallpaperSettings(
    JSON.stringify({
      id: settings['wallpaper.id'],
      blur: settings['wallpaper.blur'],
      dim: settings['wallpaper.dim'],
    }),
    PRESET_IDS,
  );
  if (wallpaper.id === CUSTOM_WALLPAPER) return;
  if (wallpaper.id !== store.id) store.choose(wallpaper.id);
  const { blur, dim } = useWallpaper.getState();
  if (wallpaper.blur !== blur || wallpaper.dim !== dim) {
    useWallpaper.getState().tune({ blur: wallpaper.blur, dim: wallpaper.dim });
  }
}

export const settingsDoc: SyncDoc<SyncedSettings> = {
  kind: 'settings',
  empty: {},
  read: readSettings,
  apply: applySettings,
  merge: mergeSettings,
  parse: parseSyncedSettings,
  subscribe: (onChange) => {
    const stops = [
      useTheme.subscribe((state, previous) => {
        if (
          state.mode !== previous.mode ||
          state.accent !== previous.accent ||
          state.aurora !== previous.aurora
        ) {
          onChange();
        }
      }),
      subscribeGlassSettings(onChange),
      useMotion.subscribe((state, previous) => {
        if (
          state.backdrop !== previous.backdrop ||
          state.player !== previous.player ||
          state.speed !== previous.speed ||
          state.strength !== previous.strength
        ) {
          onChange();
        }
      }),
      useWallpaper.subscribe((state, previous) => {
        if (
          state.id !== previous.id ||
          state.blur !== previous.blur ||
          state.dim !== previous.dim
        ) {
          onChange();
        }
      }),
    ];
    return () => {
      for (const stop of stops) stop();
    };
  },
};
