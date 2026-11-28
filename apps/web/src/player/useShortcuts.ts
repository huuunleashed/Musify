import { useEffect } from 'react';
import { useNavigate } from 'react-router';
import { usePlayer } from './store';

const SEEK_STEP_SECONDS = 5;
const VOLUME_STEP = 0.1;

/** Keys that belong to the control under focus, not to the player. */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  // Range inputs use the arrow keys themselves; text inputs use everything.
  return target instanceof HTMLInputElement;
}

/**
 * Keyboard control of playback from anywhere in the app:
 * Space or K play/pause, ←/→ seek, Shift+←/→ previous/next, ↑/↓ volume,
 * M mute, / search.
 */
export function usePlayerShortcuts(): void {
  const navigate = useNavigate();

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
      if (isTyping(event.target)) return;
      const player = usePlayer.getState();

      if (event.key === '/') {
        event.preventDefault();
        player.setExpanded(false);
        void navigate('/search');
        return;
      }
      if (!player.current) return;

      // Space on a focused button must still press that button.
      const onButton =
        event.target instanceof HTMLElement && event.target.closest('button, a') !== null;
      const handlers: Record<string, (() => void) | undefined> = {
        ' ': onButton ? undefined : player.toggle,
        k: player.toggle,
        m: player.toggleMuted,
        ArrowRight: event.shiftKey
          ? player.next
          : () => player.seek(player.position + SEEK_STEP_SECONDS),
        ArrowLeft: event.shiftKey
          ? player.previous
          : () => player.seek(player.position - SEEK_STEP_SECONDS),
        ArrowUp: () => player.setVolume(player.volume + VOLUME_STEP),
        ArrowDown: () => player.setVolume(player.volume - VOLUME_STEP),
      };
      const handler = handlers[event.key.length === 1 ? event.key.toLowerCase() : event.key];
      if (!handler) return;
      event.preventDefault();
      handler();
    };

    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [navigate]);
}
