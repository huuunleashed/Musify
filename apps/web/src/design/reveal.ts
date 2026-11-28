/**
 * Plays an appearance change (scheme, wallpaper, a whole look) as a circle of
 * the new look opening from the control that asked for it, using a View
 * Transition. Browsers without them, and anyone who asked for less motion, get
 * the change at once.
 */

import type { MouseEvent } from 'react';
import { flushSync } from 'react-dom';

export interface Point {
  x: number;
  y: number;
}

/** Where a click happened; for a keyboard "click" (no pointer), the middle of the control. */
export function originOf(event: MouseEvent<HTMLElement>): Point {
  if (event.detail > 0) return { x: event.clientX, y: event.clientY };
  const box = event.currentTarget.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
}

/** The radius that covers the whole window from a point. */
export function coveringRadius(origin: Point, width: number, height: number): number {
  return Math.hypot(Math.max(origin.x, width - origin.x), Math.max(origin.y, height - origin.y));
}

export function revealChange(change: () => void, origin?: Point): void {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (reduced || typeof document.startViewTransition !== 'function') {
    change();
    return;
  }
  const root = document.documentElement;
  const { innerWidth: width, innerHeight: height } = window;
  const at = origin ?? { x: width / 2, y: height / 2 };
  root.dataset.reveal = '';
  // Render the new state inside the callback, so the transition captures it whole.
  const transition = document.startViewTransition(() => flushSync(change));
  transition.ready
    .then(() => {
      const radius = coveringRadius(at, width, height);
      root.animate(
        {
          clipPath: [
            `circle(0px at ${at.x}px ${at.y}px)`,
            `circle(${radius}px at ${at.x}px ${at.y}px)`,
          ],
        },
        {
          duration: 620,
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          pseudoElement: '::view-transition-new(root)',
        },
      );
    })
    .catch(() => undefined);
  transition.finished
    .catch(() => undefined)
    .finally(() => {
      delete root.dataset.reveal;
    });
}
