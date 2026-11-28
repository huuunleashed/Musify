/**
 * Whether reloading the page right now would interrupt the listener. A new
 * build is applied by reloading, so it waits while this is true.
 */
export function isBusy(playbackStatus: string, inRoom = false): boolean {
  // In a shared room a reload drops the listener out, even while the room is paused.
  return inRoom || playbackStatus === 'playing' || playbackStatus === 'loading';
}
