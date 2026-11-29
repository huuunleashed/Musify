/**
 * What kind of device the page runs on, where behaviour has to differ and no
 * feature test can tell. Pure checks, with the browser's values read once.
 */

/**
 * iPhone, iPad or iPod. An iPad asks for desktop pages and calls itself a
 * Mac; only its touch screen gives it away. Every browser on these is WebKit,
 * whatever its user agent says.
 */
export function isAppleTouch(userAgent: string, maxTouchPoints: number): boolean {
  return /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
}

export const appleTouch =
  typeof navigator !== 'undefined' && isAppleTouch(navigator.userAgent, navigator.maxTouchPoints);
