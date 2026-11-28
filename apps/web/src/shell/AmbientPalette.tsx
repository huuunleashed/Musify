import { useEffect } from 'react';
import { artworkSource } from '@/design/Artwork';
import { useAmbient } from '@/design/ambient';
import { accentPalette, useTheme } from '@/design/theme';
import { applyPalette, loadPalette } from '@/lib/palette';
import { usePlayer } from '@/player/store';

/**
 * Keeps the colours in step with what is playing, else the page's art. The
 * aurora follows them too unless the listener pinned an accent, in which case
 * it is lit in that accent's family instead.
 */
export function AmbientPalette() {
  const playing = usePlayer((state) => state.current?.thumbnail ?? null);
  const pageArt = useAmbient((state) => state.pageArt);
  const accent = useTheme((state) => state.accent);
  const url = playing ?? pageArt;

  useEffect(() => {
    const pinned = accentPalette(accent);
    if (pinned) applyPalette(pinned, 'field');
    if (!url) {
      applyPalette(null, 'art');
      if (!pinned) applyPalette(null, 'field');
      return;
    }
    let stale = false;
    void loadPalette(artworkSource(url, 'sm').src).then((palette) => {
      if (stale) return;
      applyPalette(palette, 'art');
      if (!pinned) applyPalette(palette, 'field');
    });
    return () => {
      stale = true;
    };
  }, [url, accent]);

  return null;
}
