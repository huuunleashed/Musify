/**
 * Service worker registration and updates.
 *
 * A new build is applied by reloading the page, and a reload stops the music.
 * So an update waits: it is applied at once only when nothing is playing, and
 * otherwise as soon as playback pauses. (Ported from the legacy app, which had
 * the same rule for exactly this reason.)
 */

import { registerSW } from 'virtual:pwa-register';
import { toast } from '@/design/toast';
import { usePlayer } from '@/player/store';
import { useRooms } from '@/rooms/store';
import { isBusy } from './pwa-rules';

export function registerServiceWorker(): void {
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return;

  let waiting = false;
  let announced = false;

  const apply = registerSW({
    onNeedRefresh() {
      waiting = true;
      applyWhenIdle();
    },
    onRegisteredSW(_url, registration) {
      if (!registration) return;
      // A tab left open for days should still notice a release when it comes back.
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible')
          void registration.update().catch(() => undefined);
      });
    },
  });

  function applyWhenIdle() {
    if (!waiting) return;
    const inRoom = useRooms.getState().connection !== 'idle';
    if (isBusy(usePlayer.getState().status, inRoom)) {
      if (!announced) {
        announced = true;
        toast(
          inRoom
            ? 'Có bản cập nhật — sẽ áp dụng khi bạn rời phòng nghe chung.'
            : 'Có bản cập nhật — sẽ áp dụng khi bạn tạm dừng nhạc.',
        );
      }
      return;
    }
    waiting = false;
    void apply(true);
  }

  usePlayer.subscribe((state, previous) => {
    if (state.status !== previous.status) applyWhenIdle();
  });
  useRooms.subscribe((state, previous) => {
    if (state.connection !== previous.connection) applyWhenIdle();
  });
}
