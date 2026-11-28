import { useEffect } from 'react';
import { create } from 'zustand';

interface AmbientState {
  /** Artwork the current page wants the aurora to follow when nothing is playing. */
  pageArt: string | null;
  setPageArt: (url: string | null) => void;
}

export const useAmbient = create<AmbientState>((set) => ({
  pageArt: null,
  setPageArt: (pageArt) => set({ pageArt }),
}));

/** Lets a page nominate artwork for the aurora while it is mounted. */
export function usePageArt(url: string | null): void {
  const setPageArt = useAmbient((state) => state.setPageArt);
  useEffect(() => {
    setPageArt(url);
    return () => setPageArt(null);
  }, [url, setPageArt]);
}
