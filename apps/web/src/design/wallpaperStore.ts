/**
 * The chosen wallpaper and the listener's own picture.
 *
 * Settings (which picture, blur, dim) are small and live in localStorage. The
 * listener's picture is resized and re-encoded on the device, then kept as a
 * Blob in IndexedDB (`musify-wallpaper`), never on a server.
 */

import { create } from 'zustand';
import { toneOf, useTheme } from './theme';
import {
  CUSTOM_MAX_EDGE,
  CUSTOM_WALLPAPER,
  DEFAULT_WALLPAPER,
  NO_WALLPAPER,
  effectiveDim,
  WALLPAPER_STORAGE_KEY,
  fitWithin,
  measureLight,
  parseWallpaperSettings,
  refuseFile,
  type ImageLight,
  type WallpaperId,
  type WallpaperSettings,
} from './wallpaper';
import { WALLPAPER_PRESETS, wallpaperPreset } from './wallpapers';
import { formerDatabasesMoved } from '@/lib/formerNames';

const DB_NAME = 'musify-wallpaper';
const STORE = 'pictures';
const CUSTOM_KEY = 'custom';
const LIGHT_SAMPLE = 24;

interface StoredPicture {
  blob: Blob;
  light: ImageLight;
}

export interface CustomPicture {
  /** Object URL of the stored Blob, for this page's lifetime. */
  url: string;
  light: ImageLight;
}

/** What the backdrop should draw. */
export type Backdrop =
  | { kind: 'aurora' }
  /** The listener's picture is chosen but not read from storage yet: draw only the canvas. */
  | { kind: 'pending' }
  | { kind: 'picture'; src: string; focus: string };

// --- IndexedDB ------------------------------------------------------------------

let opening: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  opening ??= formerDatabasesMoved()
    .then(
      () =>
        new Promise<IDBDatabase>((resolve, reject) => {
          const request = window.indexedDB.open(DB_NAME, 1);
          request.onupgradeneeded = () => {
            if (!request.result.objectStoreNames.contains(STORE)) {
              request.result.createObjectStore(STORE);
            }
          };
          request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => {
              db.close();
              opening = null;
            };
            resolve(db);
          };
          request.onerror = () => reject(request.error ?? new Error('IndexedDB is unavailable'));
          request.onblocked = () => reject(new Error('IndexedDB is blocked by another tab'));
        }),
    )
    .catch((error: unknown) => {
      opening = null;
      throw error;
    });
  return opening;
}

async function run<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  const db = await open();
  return new Promise<T>((resolve, reject) => {
    const request = action(db.transaction(STORE, mode).objectStore(STORE));
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error('IndexedDB request failed'));
  });
}

function isStoredPicture(value: unknown): value is StoredPicture {
  if (typeof value !== 'object' || value === null) return false;
  const { blob, light } = value as Record<string, unknown>;
  if (!(blob instanceof Blob) || typeof light !== 'object' || light === null) return false;
  const { luminance, spread } = light as Record<string, unknown>;
  return typeof luminance === 'number' && typeof spread === 'number';
}

// --- Preparing a picture ----------------------------------------------------------

function toBlob(canvas: HTMLCanvasElement, type: string, quality: number): Promise<Blob | null> {
  return new Promise((resolve) => canvas.toBlob(resolve, type, quality));
}

/** Resizes and re-encodes a picture, and measures its light for the dim suggestion. */
async function prepare(file: File): Promise<StoredPicture> {
  // Decoding also drops anything a file carries besides pixels (metadata, scripts in SVG
  // are already refused by type). Orientation from the camera is applied.
  const bitmap = await createImageBitmap(file);
  try {
    const size = fitWithin(bitmap.width, bitmap.height, CUSTOM_MAX_EDGE);
    const canvas = document.createElement('canvas');
    canvas.width = size.width;
    canvas.height = size.height;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('no 2d context');
    context.imageSmoothingQuality = 'high';
    context.drawImage(bitmap, 0, 0, size.width, size.height);
    // WebP where the browser can write it (Safari writes PNG instead), else JPEG.
    const webp = await toBlob(canvas, 'image/webp', 0.86);
    const blob = webp?.type === 'image/webp' ? webp : await toBlob(canvas, 'image/jpeg', 0.88);
    if (!blob) throw new Error('could not encode');

    const sample = document.createElement('canvas');
    sample.width = LIGHT_SAMPLE;
    sample.height = LIGHT_SAMPLE;
    const sampleContext = sample.getContext('2d', { willReadFrequently: true });
    if (!sampleContext) throw new Error('no 2d context');
    sampleContext.drawImage(bitmap, 0, 0, LIGHT_SAMPLE, LIGHT_SAMPLE);
    const light = measureLight(sampleContext.getImageData(0, 0, LIGHT_SAMPLE, LIGHT_SAMPLE).data);
    return { blob, light };
  } finally {
    bitmap.close();
  }
}

// --- Store ------------------------------------------------------------------------

const PRESET_IDS = WALLPAPER_PRESETS.map((preset) => preset.id);

function load(): WallpaperSettings {
  try {
    return parseWallpaperSettings(window.localStorage.getItem(WALLPAPER_STORAGE_KEY), PRESET_IDS);
  } catch {
    return DEFAULT_WALLPAPER;
  }
}

function save({ id, blur, dim }: WallpaperSettings): void {
  try {
    window.localStorage.setItem(WALLPAPER_STORAGE_KEY, JSON.stringify({ id, blur, dim }));
  } catch {
    // Storage blocked: the choice lasts for this page only.
  }
}

interface WallpaperState extends WallpaperSettings {
  custom: CustomPicture | null;
  /** Whether storage has been read; before that a stored picture is not known. */
  customLoaded: boolean;
  /** A picture is being prepared. */
  preparing: boolean;
  /** Shows a picture (or the aurora, for `none`); a new picture starts with the automatic cover. */
  choose: (id: WallpaperId) => void;
  tune: (patch: Partial<Pick<WallpaperSettings, 'blur' | 'dim'>>) => void;
  /** Stores a file as the listener's picture and shows it. Resolves to an error to show, or null. */
  addCustom: (file: File) => Promise<string | null>;
  removeCustom: () => Promise<void>;
}

function lightOf(id: WallpaperId, custom: CustomPicture | null): ImageLight | null {
  if (id === CUSTOM_WALLPAPER) return custom?.light ?? null;
  return wallpaperPreset(id)?.light ?? null;
}

export const useWallpaper = create<WallpaperState>((set, get) => {
  const commit = (patch: Partial<WallpaperSettings>) => {
    set(patch);
    const { id, blur, dim } = get();
    save({ id, blur, dim });
  };

  return {
    ...load(),
    custom: null,
    customLoaded: false,
    preparing: false,

    choose: (id) => {
      if (id === get().id) return;
      commit({ id, dim: null });
    },

    tune: (patch) => commit(patch),

    addCustom: async (file) => {
      const refusal = refuseFile(file.type, file.size);
      if (refusal) return refusal;
      set({ preparing: true });
      try {
        const picture = await prepare(file);
        await run('readwrite', (store) => store.put(picture, CUSTOM_KEY));
        const previous = get().custom;
        if (previous) URL.revokeObjectURL(previous.url);
        set({ custom: { url: URL.createObjectURL(picture.blob), light: picture.light } });
        // A new picture is a new choice, even if "your picture" was already selected.
        commit({ id: CUSTOM_WALLPAPER, dim: null });
        return null;
      } catch {
        return 'Không đọc được ảnh này. Thử một ảnh khác.';
      } finally {
        set({ preparing: false });
      }
    },

    removeCustom: async () => {
      const previous = get().custom;
      try {
        await run('readwrite', (store) => store.delete(CUSTOM_KEY));
      } catch {
        // Storage unavailable: nothing was stored to begin with.
      }
      if (previous) URL.revokeObjectURL(previous.url);
      set({ custom: null });
      if (get().id === CUSTOM_WALLPAPER) commit({ id: NO_WALLPAPER });
    },
  };
});

/** Call once at startup: reads the listener's picture, if there is one. */
export function initWallpaper(): void {
  void run('readonly', (store) => store.get(CUSTOM_KEY) as IDBRequest<unknown>)
    .then((stored) => {
      if (isStoredPicture(stored)) {
        useWallpaper.setState({
          custom: { url: URL.createObjectURL(stored.blob), light: stored.light },
        });
      }
    })
    .catch(() => undefined)
    .finally(() => {
      const { id, custom } = useWallpaper.getState();
      useWallpaper.setState({ customLoaded: true });
      // The picture is gone (storage cleared): fall back to the aurora.
      if (id === CUSTOM_WALLPAPER && !custom) useWallpaper.getState().choose(NO_WALLPAPER);
    });
}

/** The cover drawn over the current picture, following the scheme until the listener sets one. */
export function useWallpaperDim(): number {
  const id = useWallpaper((state) => state.id);
  const custom = useWallpaper((state) => state.custom);
  const dim = useWallpaper((state) => state.dim);
  const scheme = useTheme((state) => state.scheme);
  return effectiveDim(dim, lightOf(id, custom), toneOf(scheme));
}

/** What the backdrop draws for the current settings. */
export function useBackdrop(): Backdrop {
  const id = useWallpaper((state) => state.id);
  const custom = useWallpaper((state) => state.custom);
  const loaded = useWallpaper((state) => state.customLoaded);
  if (id === CUSTOM_WALLPAPER) {
    if (custom) return { kind: 'picture', src: custom.url, focus: '50% 50%' };
    return loaded ? { kind: 'aurora' } : { kind: 'pending' };
  }
  const preset = wallpaperPreset(id);
  return preset ? { kind: 'picture', src: preset.src, focus: preset.focus } : { kind: 'aurora' };
}
