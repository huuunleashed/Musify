/**
 * Where the server is. In development, and when the server also serves the web
 * app, it is this same site and every path stays relative. A build for a static
 * host (GitHub Pages) names the server's own address in `VITE_SERVER_ORIGIN`;
 * then requests go there and carry the sign-in cookie across sites.
 */

const configured = (import.meta.env.VITE_SERVER_ORIGIN ?? '').trim().replace(/\/+$/, '');

/** The server's origin, or '' for this same site. */
export const SERVER_ORIGIN = configured;

/** An absolute path on the server (`/api/...`) as a URL the browser can use from here. */
export function serverUrl(path: string): string {
  return `${SERVER_ORIGIN}${path}`;
}

/** Cookies go to the server whether it is this site or another one. */
export const SERVER_CREDENTIALS: RequestCredentials = SERVER_ORIGIN ? 'include' : 'same-origin';

/** A WebSocket address on the server, `wss:` wherever the page or the server is secure. */
export function socketUrl(path: string): string {
  const origin = SERVER_ORIGIN || window.location.origin;
  return `${origin.replace(/^http/, 'ws')}${path}`;
}
