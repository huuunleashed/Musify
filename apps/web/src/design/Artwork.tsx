import { useEffect, useRef, useState } from 'react';
import { addLightnessSource, gridAt, lightnessGrid, scheduleContrast } from '@/glass';

const GOOGLE_IMAGE = /^https?:\/\/[^/]*(googleusercontent\.com|ggpht\.com)\//;
const YT_VIDEO_THUMB = /^(https?:\/\/i\.ytimg\.com\/vi(?:_webp)?\/[^/]+\/)[^/.]+(\.\w+)/;

/**
 * YouTube video thumbnails are 4:3 with black bars baked in. The 16:9
 * `mqdefault` variant has none and always exists, so small art uses it; large
 * art keeps the sharper 4:3 file and is zoomed until the bars fall outside.
 */
export function artworkSource(url: string, size: 'sm' | 'lg'): { src: string; zoom: boolean } {
  if (GOOGLE_IMAGE.test(url)) {
    // The size lives after the last "="; these hosts serve any size on request.
    const cut = url.lastIndexOf('=');
    const edge = size === 'sm' ? 160 : 544;
    return { src: `${cut === -1 ? url : url.slice(0, cut)}=w${edge}-h${edge}-l90-rj`, zoom: false };
  }
  const match = YT_VIDEO_THUMB.exec(url);
  if (!match) return { src: url, zoom: false };
  const [, prefix = '', extension = '.jpg'] = match;
  return size === 'sm'
    ? { src: `${prefix}mqdefault${extension}`, zoom: false }
    : { src: `${prefix}sddefault${extension}`, zoom: true };
}

interface ArtworkProps {
  url: string | null;
  size?: 'sm' | 'lg';
  className?: string;
}

/** Square album art. Decorative: the track title is always next to it. */
export function Artwork({ url, size = 'sm', className = '' }: ArtworkProps) {
  const source = url ? artworkSource(url, size) : null;
  const box = useRef<HTMLDivElement>(null);

  // Large art is what glass most often floats over: tell it how light the art is.
  useEffect(() => {
    if (size !== 'lg' || !url) return;
    let grid: Float32Array | null = null;
    let gone = false;
    void lightnessGrid(artworkSource(url, 'sm').src).then((found) => {
      if (gone || !found) return;
      grid = found;
      scheduleContrast();
    });
    const stop = addLightnessSource({
      z: 20,
      bounds: () => box.current?.getBoundingClientRect() ?? new DOMRect(),
      sample: (fx, fy) => (grid ? gridAt(grid, fx, fy) : null),
    });
    return () => {
      gone = true;
      stop();
    };
  }, [size, url]);
  // The URL that failed, so a new URL gets a fresh attempt.
  const [failed, setFailed] = useState<string | null>(null);
  return (
    <div ref={box} className={`aspect-square overflow-hidden bg-wash ${className}`}>
      {source && failed !== source.src && (
        <img
          src={source.src}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          // Google's image hosts start refusing hot-linked requests that name the
          // page they come from; without a referrer they are served.
          referrerPolicy="no-referrer"
          // A missing image leaves the plain placeholder, never a broken-image icon.
          onError={() => setFailed(source.src)}
          className={`size-full object-cover ${source.zoom ? 'scale-[1.34]' : ''}`}
        />
      )}
    </div>
  );
}
