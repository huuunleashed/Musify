/** How far (px) the Now Playing sheet must be pulled down to close on release. */
const DISMISS_DISTANCE = 140;
/** A shorter pull still closes it if released at this speed (px/s) or faster… */
const FLICK_VELOCITY = 600;
/** …as long as it moved at least this far, so a jittery tap is not a flick. */
const FLICK_MIN_DISTANCE = 24;

/** Whether releasing the sheet at this offset and speed should close it. */
export function shouldDismiss(offsetY: number, velocityY: number): boolean {
  return offsetY > DISMISS_DISTANCE || (offsetY > FLICK_MIN_DISTANCE && velocityY > FLICK_VELOCITY);
}
