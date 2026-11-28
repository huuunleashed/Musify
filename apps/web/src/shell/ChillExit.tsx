import { Eye } from 'lucide-react';
import { motion } from 'motion/react';
import { useEffect, useRef, useState } from 'react';
import { useChill } from '@/design/chill';
import { originOf } from '@/design/reveal';
import { Glass } from '@/glass';
import { usePlayer } from '@/player/store';

/** How long the screen stays still before the way back slides away and the pointer hides. */
const IDLE_MS = 3500;

/** Keys that belong to a control being typed into. */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  );
}

/**
 * C toggles Chill mode from anywhere; Escape leaves it (after closing the Now
 * Playing sheet, which takes Escape first). Leaving a page also leaves it, so
 * the back button never lands on a page that is hidden.
 */
export function useChillKeys(pathname: string): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
      if (isTyping(event.target)) return;
      // A dialog takes its own keys; Escape there closes the dialog, nothing more.
      if (document.querySelector('dialog[open]')) return;
      const chill = useChill.getState();
      if (event.key === 'Escape') {
        if (chill.on && !usePlayer.getState().expanded) chill.leave();
        return;
      }
      if (event.key.toLowerCase() === 'c' && !usePlayer.getState().expanded) {
        event.preventDefault();
        chill.toggle();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    useChill.getState().leave({ animate: false });
  }, [pathname]);
}

/**
 * The way back from Chill mode: one glass button in the corner. It slides out
 * of the way, and the pointer hides, while nothing moves; any touch, pointer
 * movement or key brings both back.
 */
export function ChillExit() {
  const leave = useChill((state) => state.leave);
  const [idle, setIdle] = useState(false);
  const button = useRef<HTMLElement>(null);

  useEffect(() => {
    // The control that turned Chill mode on may have been on the page that just
    // went away; then focus would be lost, so it comes here.
    const active = document.activeElement;
    if (!active || active === document.body || !active.checkVisibility()) {
      button.current?.focus({ preventScroll: true });
    }
  }, []);

  useEffect(() => {
    const root = document.documentElement;
    let timer = window.setTimeout(() => setIdle(true), IDLE_MS);
    const wake = () => {
      setIdle(false);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setIdle(true), IDLE_MS);
    };
    const events = ['pointermove', 'pointerdown', 'keydown', 'wheel', 'touchstart'] as const;
    for (const name of events) window.addEventListener(name, wake, { passive: true });
    return () => {
      window.clearTimeout(timer);
      for (const name of events) window.removeEventListener(name, wake);
      delete root.dataset.chillIdle;
    };
  }, []);

  useEffect(() => {
    if (idle) document.documentElement.dataset.chillIdle = '';
    else delete document.documentElement.dataset.chillIdle;
  }, [idle]);

  return (
    // Moved, never faded: it is glass.
    <motion.div
      initial={{ y: -96 }}
      animate={{ y: idle ? -96 : 0 }}
      transition={{ type: 'spring', stiffness: 320, damping: 32 }}
      data-behind-sheet
      className="fixed right-[max(0.75rem,env(safe-area-inset-right))] top-[max(0.75rem,env(safe-area-inset-top))] z-40 md:right-6 md:top-5"
    >
      <Glass
        as="button"
        ref={button}
        type="button"
        onClick={(event) => leave({ origin: originOf(event) })}
        aria-label="Hiện giao diện (Esc)"
        className="flex h-11 items-center gap-2 rounded-full px-4 text-sm font-semibold"
      >
        <Eye aria-hidden="true" className="size-4" />
        Hiện giao diện
      </Glass>
    </motion.div>
  );
}
