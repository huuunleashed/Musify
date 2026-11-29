/**
 * Relax mode (Chế độ thư giãn): the page and the navigation step aside and a
 * screen of widgets takes their place (features/relax). A screen to leave on
 * while listening.
 *
 * The page is hidden by CSS from `data-relax` on <html> (anything marked
 * `data-relax-hide` goes), so it stays mounted: its state, and the scroll
 * position remembered here, are there when it comes back. Not remembered
 * across reloads: a reload always shows the app.
 */

import { create } from 'zustand';
import { revealChange, type Point } from './reveal';

interface RelaxState {
  on: boolean;
  /** Opens relax mode, revealed from `origin` (the control that asked). */
  enter: (origin?: Point) => void;
  /** Brings the page back; `animate: false` for a change the listener did not make (navigation). */
  leave: (options?: { origin?: Point; animate?: boolean }) => void;
  toggle: (origin?: Point) => void;
}

/** Where the page was, and what had focus, when it stepped aside. */
let saved: { scroll: number; focus: HTMLElement | null } = { scroll: 0, focus: null };

export const useRelax = create<RelaxState>((set, get) => ({
  on: false,

  enter: (origin) => {
    if (get().on) return;
    saved = {
      scroll: window.scrollY,
      focus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    revealChange(() => {
      document.documentElement.dataset.relax = '';
      set({ on: true });
    }, origin);
  },

  leave: ({ origin, animate = true } = {}) => {
    if (!get().on) return;
    const change = () => {
      delete document.documentElement.dataset.relax;
      delete document.documentElement.dataset.relaxIdle;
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
