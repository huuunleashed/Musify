# Architecture

How Musify is put together. The skills in `.agents/skills` go deeper on each part.

## Processes

```
                      ┌───────────────────────── Rust server (apps/server) ─────────────────────────┐
 browser ── /api ──►  │ search · charts · artists · lyrics · suggestions · import · audio + cache   │ ──► YouTube Music (rustypipe)
         ── /ws  ──►  │ CORS · rate limits · the built web app with a fallback for app routes       │ ──► yt-dlp ──► YouTube
                      └──────────────┬──────────────────────────────────────────────────────────────┘ ──► LRCLIB
                                     │ everything it does not answer, WebSocket upgrades included
                                     ▼
                      ┌───────────── Express (backend) ─────────────┐
                      │ accounts · admin · announcements · avatars   │ ──► JSON files on disk
                      │ play statistics · password reset · rooms     │ ──► SMTP (password reset, optional)
                      └──────────────────────────────────────────────┘
```

- **The Rust server is the front door.** The browser only ever talks to it. Routes
  it owns carry `x-musify-served-by: rust`; the rest are forwarded unchanged
  (`proxy.rs`), so Express can be retired one area at a time.
- **Express** keeps accounts, admin, rooms and everything around them until they
  move to Rust. Its data is JSON files under `ADMIN_DATA_DIR`; rooms live in memory.
- **In development** the Vite server on 3100 serves the web app and sends `/api`
  and `/ws` to Rust on 4000, which forwards to Express on 4001.
- **Deployed**, one container on Railway runs both servers; Rust listens on the
  public port and also serves the built web app. YouTube refuses Railway's own
  address, so the server's outbound traffic to YouTube goes through Cloudflare WARP,
  run inside the container as a local proxy. GitHub Pages serves a second copy of
  the web app that talks to that container across sites. See `DEPLOY.md`.

## Web app (`apps/web/src`)

| Folder | Holds |
| --- | --- |
| `app` | Entry pieces: router, service worker updates, install prompt, the carry-over of data from the app's former name. |
| `shell` | App chrome: the shell layout, navigation, the aurora backdrop, Chill mode's way out. |
| `design` | Shared UI and the design system: tokens, schemes, wallpapers, dialogs, popovers, toasts, page frame. |
| `glass` | The Liquid Glass engine. |
| `player` | Playback: the audio element, queue, session restore, Now Playing, lyrics, shortcuts. |
| `library` | Favourites, playlists, history, statistics, taste, the play log, import and export. |
| `tracks` | Track UI used everywhere: rows, menus, shelves. |
| `downloads` | Offline copies in IndexedDB, and the iOS MP4 header fix. |
| `rooms` | Listen Together: wire protocol, clock sync, room state, the socket. |
| `account` | Who is signed in, profile pictures, announcements. |
| `features/*` | One folder per screen: home, search, charts, artist, library, rooms, account, settings, notices, admin, wrap-up, the glass lab. Features never import each other. |
| `lib` | Cross-cutting helpers: the API client, the server address, palettes from artwork, lyrics parsing. |

**State.** Server data goes through TanStack Query. Client state is small zustand
stores, one per concern, persisted to localStorage where it should survive a reload.
Anything large lives in IndexedDB: downloads (`musify-downloads`), the play log
(`musify-plays`) and the listener's own wallpaper (`musify-wallpaper`).

**Local first.** The library, history, statistics, Wrap-Up and settings live on the
device. An account adds sign-in, a profile picture, announcements, rooms and the
server's own listening statistics, nothing more yet.

**Pure logic in plain modules.** Queue rules, palettes, lyrics, room sync, stats,
import matching and the like are plain TypeScript with unit tests beside them; the
React and network layers stay thin on top.

**Theming.** Colour tokens are plain CSS variables per scheme (`design/themes.css`),
mapped into Tailwind with `@theme inline` (`design/tokens.css`). Any element with
`data-theme` and `data-tone` draws its subtree in that scheme, which is how the
previews in Settings show the real app in miniature. Two palettes come from the
artwork (`lib/palette.ts`): `--aurora-*` for the backdrop (or the pinned accent) and
`--art-*` for the Now Playing sheet.

**Motion.** `motion` for springs and layout; View Transitions for the circular reveal
when the look changes. Glass is moved, never faded: an ancestor with opacity below 1
cuts the glass off from what is behind it.

## Liquid Glass (`apps/web/src/glass`)

Real refraction, computed per element:

1. `optics.ts` (pure, tested) turns an element's size and shape into a displacement
   map from Snell's law over a rounded bezel, plus a specular rim.
2. `filters.ts` keeps an SVG `<filter>` per size and shares it between elements,
   with three passes for chromatic dispersion.
3. `engine.ts` watches each glass element's size and points it at the right filter
   through CSS variables. `glass.css` is the material.
4. `mode.ts` picks a tier: **refract** (SVG backdrop filter, Chromium), **frost**
   (blur and tint, everywhere else) or **solid** (reduced transparency).

One number, clarity, sets tint, blur and how much the backdrop is dimmed or lifted.
The Glass Lab (`/lab/glass`) tunes the optics live on every surface in the app.

## Rust server (`apps/server/src`)

| Module | Role |
| --- | --- |
| `main.rs`, `config.rs` | Startup and configuration from the environment. |
| `routes/` | One module per area: health, lyrics, charts, search and artists, recommendations, import, stream, admin figures. |
| `ytmusic.rs` | The YouTube Music client behind `MusicSource` and `ListSource` traits, so the logic is tested offline. |
| `search/`, `artist.rs`, `charts.rs`, `recommend.rs`, `import.rs`, `lyrics/` | The logic of each area. |
| `stream/` | Audio: format choice, the resolver (InnerTube and yt-dlp), a disk cache that can be read while it downloads, Range requests, the Apple MP4 fix. |
| `proxy.rs` | Forwarding to Express, WebSocket tunnel included. |
| `cors.rs`, `rate_limit.rs`, `cache.rs` | Cross-cutting: origins, per-client limits, time-based caches. |

**Audio.** A track starts from YouTube's InnerTube address, which answers in 0.2 s
but serves only the first minute or so; the rest of the file comes from the address
yt-dlp resolves, in the same encoding, and the join is checked. Listeners share one
download; the cache drops the least recently played tracks over its size limit.

## Express (`backend/src`)

| File | Role |
| --- | --- |
| `index.js` | The app: CORS, rate limits, trusted proxies, routes, the rooms WebSocket. |
| `routes/admin.js`, `lib/adminStore.js` | Accounts, sessions and the device cookie, sign-up requests, users, announcements, statistics, Wrap-Up. |
| `routes/rooms.js`, `lib/roomManager.js` | Listen Together rooms. |
| `routes/avatar.js` | Profile pictures. |
| `routes/passwordReset.js`, `lib/passwordReset.js` | Password reset by email. |
| `lib/serverHealth.js`, `lib/powerLogStore.js` | Host health for the admin area. |

## Contracts

Every route and WebSocket message, with its shape and who serves it, is in
`api-contract.md`. A route that moves to Rust keeps its shape unless a difference is
written down there.
