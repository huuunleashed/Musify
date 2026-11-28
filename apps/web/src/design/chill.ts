/**
 * Chill mode: the page and the navigation step aside, leaving the backdrop
 * (wallpaper or aurora) and the player. A screen to leave on while listening.
 *
 * Hiding is done by CSS from `data-chill` on <html> (any element marked
 * `data-chill-hide` goes), so the page stays mounted: its state, and the scroll
 * position remembered here, are there when it comes back. Not remembered across
 * reloads: a reload always shows the app.
 */

import { create } from 'zustand';
import { revealChange, type Point } from './reveal';

interface ChillState {
  on: boolean;
  /** Hides the page, opening from `origin` (the control that asked). */
  enter: (origin?: Point) => void;
  /** Brings the page back; `animate: false` for a change the listener did not make (navigation). */
  leave: (options?: { origin?: Point; animate?: boolean }) => void;
  toggle: (origin?: Point) => void;
}

/** Where the page was, and what had focus, when it stepped aside. */
let saved: { scroll: number; focus: HTMLElement | null } = { scroll: 0, focus: null };

export const useChill = create<ChillState>((set, get) => ({
  on: false,

  enter: (origin) => {
    if (get().on) return;
    saved = {
      scroll: window.scrollY,
      focus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    revealChange(() => {
      document.documentElement.dataset.chill = '';
      set({ on: true });
    }, origin);
  },

  leave: ({ origin, animate = true } = {}) => {
    if (!get().on) return;
    const change = () => {
      delete document.documentElement.dataset.chill;
      set({ on: false });
      // The page is laid out again as soon as the attribute goes; put it back where it was.
      window.scrollTo(0, saved.scroll);
      if (saved.focus?.isConnected) saved.focus.focus({ preventScroll: true });
    };
    if (animate) revealChange(change, origin);
    else change();
  },

  toggle: (origin) => {
    if (get().on) get().leave({ origin });
    else get().enter(origin);
  },
}));
