# Musify

A music streaming web app with a Vietnamese interface, real Liquid Glass and a Rust
server. It plays the YouTube Music catalogue, keeps your library on your device and
in step across your devices when you sign in, works offline, and lets friends
listen together in sync.

**Try it:** [huuunleashed.github.io/Musify](https://huuunleashed.github.io/Musify/)

![Musify on a desktop: home page with glass navigation, shelves of songs and the player bar](docs/screenshots/home-desktop.webp)

<p align="center">
  <img src="docs/screenshots/player-mobile.webp" alt="The full-screen player on a phone, with synced lyrics" width="260">
  <img src="docs/screenshots/charts-mobile.webp" alt="Charts on a phone, with the tab bar at the bottom" width="260">
  <img src="docs/screenshots/appearance-mobile.webp" alt="Appearance settings with previews of each colour scheme" width="260">
</p>

## What it does

**Listening**

- Search songs and artists, charts for six regions (Việt Nam, global, US-UK, Korea,
  China, Japan), artist pages, and a home page built from what you play.
- A full-screen player with synced lyrics you can tap to seek, a queue you can
  rearrange, shuffle and repeat, a sleep timer, and similar songs when the queue ends.
- First audio in about half a second for a song the server has never seen.
- Keyboard shortcuts, media keys and lock-screen controls.

**Your library**

- Favourites, playlists and listening history, stored on your device and synced to
  your account when you sign in, together with your look (scheme, accent, glass,
  wallpaper).
- Import playlists from YouTube, YouTube Music or Spotify links, a pasted list or a
  CSV export; export and restore the whole library as a file.
- Play statistics and **Musify Conclude**, a monthly and yearly recap you swipe
  through as a deck of glass cards, with a poster to share.

**Offline**

- Install it as an app. Download songs to the browser and play them with no network.

**Listen Together**

- Rooms where everyone hears the same moment of the same song: a shared queue,
  suggestions and votes, chat with mentions, and host controls.

**Look and feel**

- Liquid Glass that actually refracts what is behind it (Chromium browsers; frosted
  glass elsewhere), with a clarity slider and a lab for tuning the optics.
- Six colour schemes, accent colours, wallpapers (or your own picture), and one-tap
  looks that combine them. The light behind the app follows the album art.
- Relax mode (Chế độ thư giãn): a screen of widgets you arrange on a grid (clock,
  waveform, player, lyrics, queue, calendar with the lunar date, notes, focus timer,
  breathing guide), one layout per screen shape.
- A 10-band equalizer, and backgrounds that breathe, with a setting for less motion.

**Accounts**

- Sign-up requests approved by an admin, password reset by e-mail code, profile
  pictures, announcements, and a list of the devices you are signed in on, each of
  which you can sign out.
- An admin area for people, announcements, Musify Conclude and server health.

## How it fits together

```
 browser ──► Rust server (apps/server) ──────────► YouTube Music, LRCLIB
              search, charts, artists, lyrics,      yt-dlp for audio
              suggestions, import, audio + cache,
              accounts, sync, admin ──► SQLite
              │
              └── rooms ──► Express (backend)
                             Listen Together (WebSocket)
```

| Path | What it is |
| --- | --- |
| `apps/web` | The web app: React 19, TypeScript, Vite, Tailwind 4, TanStack Query, zustand, motion. |
| `apps/web/src/glass` | The Liquid Glass engine: optics in plain TypeScript, a thin React wrapper. |
| `apps/server` | The Rust server (axum): music, audio, accounts, sync and admin, with its data in SQLite. Forwards Listen Together to Express. |
| `backend` | The Express server for Listen Together rooms, until they move to Rust. |
| `deploy`, `Dockerfile` | The container that runs both servers and the web app on one port. |
| `docs` | Architecture, deployment, the API contract and the state of the work. |

More in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Run it locally

You need [Node.js](https://nodejs.org) 22 or newer, [Rust](https://rustup.rs) (stable)
and [yt-dlp](https://github.com/yt-dlp/yt-dlp) on your `PATH`. yt-dlp works best with
[Deno](https://deno.com) installed too.

```sh
npm install
cp apps/server/.env.example apps/server/.env   # then set ADMIN_PASSWORD
cp backend/.env.example backend/.env
```

Start the three processes, each in its own terminal:

```sh
npm run dev:legacy   # Express on 4001
npm run dev:server   # Rust on 4000, forwards what it does not answer to 4001
npm run dev          # web app on 3100, sends /api and /ws to 4000
```

Open <http://localhost:3100>. Sign in as `admin` with the password from
`apps/server/.env`. Accounts are kept in `apps/server/data/musify.db`.

| Command | Does |
| --- | --- |
| `npm run check` | Typecheck, lint, format check and tests for the web app, Express tests, Rust clippy and tests. |
| `npm run build` | Production build of the web app into `apps/web/dist`. |
| `node apps/server/scripts/smoke.mjs` | End-to-end check through the Rust server, with all three processes running. |

## Deploy it

The web app is published to **GitHub Pages** for free by GitHub Actions, and the
server runs on **Railway**, which rebuilds it from `main`. Railway bills by use; the
service sleeps when nobody is listening, so it costs little. The server also serves
the whole app at its own address. Setup, settings, why not a free host, and known
limits are in [docs/DEPLOY.md](docs/DEPLOY.md).

## Contributing

Read [AGENTS.md](AGENTS.md) first: it is the guide for people and coding agents
alike, with the conventions, the commands and the playbooks in `.agents/skills`.
[docs/STATUS.md](docs/STATUS.md) says what is done, what is next and why things are
the way they are.

## Credits

Musify began as a fork of **[Aurora](https://github.com/Izzy1504/aurora-music)** by
Izzy Doan ([@Izzy1504](https://github.com/Izzy1504)) and its contributors. It has
since been rewritten from the ground up (a new web app, a Rust server, a new glass
engine), but the idea, the Vietnamese-first experience, the wallpapers, the yearly recap
personas and the account and Listen Together server all come from Aurora. Thank you.

Also built on [rustypipe](https://codeberg.org/ThetaDev/rustypipe),
[yt-dlp](https://github.com/yt-dlp/yt-dlp) and [LRCLIB](https://lrclib.net), with the
typefaces [Bricolage Grotesque](https://fonts.google.com/specimen/Bricolage+Grotesque)
and [Be Vietnam Pro](https://fonts.google.com/specimen/Be+Vietnam+Pro).

Musify is a personal, non-commercial project. It is not affiliated with YouTube,
Google or Spotify. Music and artwork belong to their owners.

## License

[MIT](LICENSE). The original copyright notice is kept alongside ours.
