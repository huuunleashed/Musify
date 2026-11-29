import { useEffect } from 'react';
import { useRelax } from '@/design/relax';
import { usePlayer } from '@/player/store';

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
 * T opens relax mode from anywhere (relax mode itself takes Escape to leave).
 * Leaving a page also leaves it, so the back button never lands on a page that
 * is hidden.
 */
export function useRelaxKeys(pathname: string): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
      if (isTyping(event.target) || event.key.toLowerCase() !== 't') return;
      // A dialog or the open player takes its own keys.
      if (document.querySelector('dialog[open]') || usePlayer.getState().expanded) return;
      if (useRelax.getState().on) return;
      event.preventDefault();
      useRelax.getState().enter();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    useRelax.getState().leave({ animate: false });
  }, [pathname]);
}
