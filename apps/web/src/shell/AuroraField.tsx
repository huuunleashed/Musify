import { useEffect, useRef, type CSSProperties } from 'react';
import { useBackdrop, useWallpaper, useWallpaperDim } from '@/design/wallpaperStore';
import {
  addLightnessSource,
  canvasLightness,
  gridAt,
  lightnessGrid,
  scheduleContrast,
} from '@/glass';

/**
 * Tells glass how light the page backdrop is: the wallpaper under its scrim, or
 * the canvas lifted a little by the aurora's lights.
 */
function useBackdropLightness(picture: string | null, dim: number) {
  const grid = useRef<Float32Array | null>(null);
  useEffect(() => {
    let gone = false;
    grid.current = null;
    if (picture) {
      void lightnessGrid(picture).then((found) => {
        if (gone) return;
        grid.current = found;
        scheduleContrast();
      });
    }
    const stop = addLightnessSource({
      z: 0,
      bounds: () => null,
      sample: (fx, fy) => {
        const canvas = canvasLightness();
        if (!picture) return canvas + (0.62 - canvas) * 0.16;
        const map = grid.current;
        return map ? gridAt(map, fx, fy) * (1 - dim) + canvas * dim : canvas;
      },
    });
    return () => {
      gone = true;
      stop();
    };
  }, [picture, dim]);
}

/**
 * Fixed backdrop behind everything: slow-moving light, or the listener's
 * wallpaper under a scrim of the canvas colour. Purely decorative.
 */
export function AuroraField() {
  const backdrop = useBackdrop();
  const blur = useWallpaper((state) => state.blur);
  const dim = useWallpaperDim();
  useBackdropLightness(backdrop.kind === 'picture' ? backdrop.src : null, dim);

  if (backdrop.kind === 'pending') return <div className="aurora-field" aria-hidden="true" />;
  if (backdrop.kind === 'picture') {
    return (
      <div
        className="aurora-field"
        aria-hidden="true"
        style={{ '--wallpaper-blur': `${blur}px`, '--wallpaper-dim': dim } as CSSProperties}
      >
        <img
          // A new picture mounts afresh, so it fades in rather than snapping.
          key={backdrop.src}
          src={backdrop.src}
          alt=""
          decoding="async"
          className="wallpaper-image"
          style={{ objectPosition: backdrop.focus }}
        />
        <div className="wallpaper-scrim" />
      </div>
    );
  }
  return (
    <div className="aurora-field" aria-hidden="true">
      <div className="aurora-light" />
      <div className="aurora-light" />
      <div className="aurora-light" />
      <div className="aurora-light" />
      <div className="aurora-grain" />
    </div>
  );
}
