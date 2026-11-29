/** Sleep timer arithmetic, apart from the store and the screen. */

/** What the wheel offers, in minutes: every minute up to ten, then every five up to four hours. */
export const SLEEP_MINUTES: readonly number[] = [
  ...Array.from({ length: 10 }, (_, index) => index + 1),
  ...Array.from({ length: 46 }, (_, index) => 15 + index * 5),
];

export const SLEEP_PRESETS: readonly number[] = [15, 30, 45, 60, 90];

/** The wheel's index closest to `minutes`. */
export function nearestSleepIndex(minutes: number): number {
  let best = 0;
  SLEEP_MINUTES.forEach((value, index) => {
    const current = SLEEP_MINUTES[best] ?? 0;
    if (Math.abs(value - minutes) < Math.abs(current - minutes)) best = index;
  });
  return best;
}

/** "45 phút", "1 giờ", "1 giờ 30 phút". */
export function minutesLabel(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours === 0) return `${rest} phút`;
  return rest === 0 ? `${hours} giờ` : `${hours} giờ ${rest} phút`;
}

/** Time left as a clock: "4:05", "1:02:09". */
export function remainingClock(milliseconds: number): string {
  const total = Math.max(0, Math.ceil(milliseconds / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (value: number) => String(value).padStart(2, '0');
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`;
}
