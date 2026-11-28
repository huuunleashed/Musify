import type { CSSProperties } from 'react';
import { useBackdrop, useWallpaper, useWallpaperDim } from '@/design/wallpaperStore';

/**
 * Fixed backdrop behind everything: slow-moving light, or the listener's
 * wallpaper under a scrim of the canvas colour. Purely decorative.
 */
export function AuroraField() {
  const backdrop = useBackdrop();
  const blur = useWallpaper((state) => state.blur);
  const dim = useWallpaperDim();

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
