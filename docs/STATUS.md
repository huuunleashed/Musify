# Where Musify stands

The state of the work: what is built, the decisions behind it, what is missing, and
what comes next. Update it in the same change as the work it describes, and add a line
to the log at the end. How the pieces fit is in `ARCHITECTURE.md`; how to work is in
`AGENTS.md` and the skills.

## Goals

The owner's brief for the rewrite, still the yardstick for every change:

- Better than the app it came from in every way: modular typed code, performance,
  strong mobile support.
- Real Liquid Glass with actual refraction, a beautiful player, rich motion.
- A Rust server.
- The interface stays Vietnamese. Code, comments and docs are English.

## What is built

| Area | State | Where |
| --- | --- | --- |
| Search, charts, artists, home shelves | Done | `features/{search,charts,artist,home}`, Rust |
| Player, queue, lyrics, sleep timer, autoplay | Done | `player`, Rust `/lyrics` |
| Library, playlists, history, import, export | Done, on the device | `library`, Rust `/import/resolve` |
| Audio streaming and cache | Done | Rust `stream` |
| Personalised suggestions | Done | `library/taste.ts`, Rust `/recommendations/personalized` |
| Offline downloads, installable app | Done | `downloads`, `app/pwa.ts` |
| Listen Together | Done | `rooms`, Express `routes/rooms.js` |
| Accounts, profile pictures | Local accounts only | `account`, Express `routes/admin.js` |
| Admin area, announcements, Wrap-Up | Done | `features/{admin,notices,wrapup}`, Express |
| Appearance: schemes, accents, wallpapers, looks, Chill mode | Done | `design`, `features/settings` |
| Liquid Glass | Refraction in Chromium, frost elsewhere | `glass` |
| Deployment | Live: web app on GitHub Pages, server on Railway | `.github/workflows/pages.yml`, `Dockerfile`, `deploy/`, `docs/DEPLOY.md` |
| Android and desktop shells | Removed; to be rebuilt on `apps/web` | — |

Tests: 293 in the web app, 167 in Rust, 6 in Express. The smoke test checks 25
things end to end.

## Decisions

Each of these was made on purpose. Change one only with a reason, and record it here.

**Server**

- **Rust is the front door.** It answers the routes it owns and forwards everything
  else, WebSocket upgrades included, to Express. Routes move one area at a time and
  keep their shapes; a deliberate difference is written into `api-contract.md`.
- **rustypipe for YouTube Music metadata**, no Node sidecar. It needs a C compiler
  to build (its JavaScript engine).
- **How a track is fetched.** InnerTube answers in 0.2 s but YouTube only serves
  about the first 65 seconds from that address; yt-dlp takes 4–8 s and serves the
  whole track. Playback starts from the first, the file continues from the second
  in the same encoding, and the join is checked. Result: first audio in about 0.4 s.
  Details in the `rust-server` skill.
- **Playlist import** reads YouTube lists through `music_playlist()` first (plain
  `playlist()` fails on YouTube's current response) and "RD…" mixes as a radio.
- **Accounts live in Express's local JSON store** until they move to Rust. Express
  can also run against Supabase (`SUPABASE_URL`, `SUPABASE_SERVICE_ROLE_KEY`,
  `supabase/schema.sql`), but the web app cannot sign in through Supabase Auth, so
  that mode is unsupported.
- **The server runs on Railway** (Hobby plan, billed by use, sleeps when idle,
  Singapore, a volume at `/data`). Hugging Face made Docker Spaces paid, and the
  free 0.1-CPU tiers (Render, Koyeb) cut every song off after a minute because
  yt-dlp needs about 60 s there. Details in `DEPLOY.md`.
- **Cross-site deployment.** The web app reads the server's address from
  `VITE_SERVER_ORIGIN` at build time and sends credentials only then. The device
  cookie is `SameSite=None; Secure; Partitioned`. CORS allows localhost, the
  Capacitor schemes and `CORS_ORIGIN`, nothing else. Rate limits read the client
  address from `X-Forwarded-For` only as far as the configured number of proxies.

**Web app**

- **Local first.** Library, history, statistics, Wrap-Up's play log, downloads,
  wallpapers and settings live on the device. Syncing needs a library store on our
  own server first.
- **A play counts after 30 s** (or half a short track). History records at the
  first sound.
- **Listen Together:** followers cannot change track, seek or skip; a follower may
  pause for themselves, and play then means "take me to where the room is". Only
  the host moves the room on at the end of a track. After the shared queue the
  leader's own queue plays, then similar songs. The player knows nothing about rooms;
  rooms drive it through a `SessionLink`.
- **Glass:** one number, clarity, drives tint, blur and backdrop dimming; at 100 %
  there is almost no blur. Owner's defaults: transparency on, clarity 0.95, lens on,
  bezel 27, refraction 50, dispersion 0.1, specular 0.65, light angle 0.
- **Desktop uses the whole screen:** no max widths on content, columns that add up
  as the window widens, two panes on wide screens.
- **Accent colours light the aurora** in their family of hues; "Theo ảnh bìa"
  follows the artwork. The Now Playing sheet always follows the artwork.
- **Wallpaper cover is automatic** until the listener moves the slider: measured
  from the picture against the scheme's tone.
- **No activity heartbeat.** It tells the admin what each listener is doing right
  now; it needs a visible setting before it is turned on.

## Missing compared with Aurora

Behaviour the original app had that is not here yet. Enough detail to rebuild each.

- **Player:** crossfade, EQ, a shared-element morph from the dock into the
  full-screen player.
- **Mobile audio:** Aurora's Android background-playback fixes. (The iOS MP4 header
  fix is done, on the server and for saved copies.)
- **Accounts:** Supabase sign-in, syncing the library and settings to an account,
  the activity heartbeat.
- **Admin:** the live activity tab (needs the heartbeat), the electricity price and
  energy figures (Linux-only data).
- **Maintenance:** the `[[maintenance:lock]]` variant put listeners into an
  offline-only mode; it now shows the same banner as a plain maintenance notice. No
  full-page view when the server cannot be reached.
- **Announcements:** system notifications on the device for new notices.
- **Wrap-Up:** the admin-only 3D presentation and its demo mode; the "top N% fan"
  figure. Wrap-Up counts this device only.
- **Playlist import:** Spotify's Web API for playlists past 100 tracks; importing
  into an existing playlist.
- **Downloads:** choosing a lower quality (the server supports `q=low`).
- **Listen Together:** "play this list in the room now" (replace the shared queue);
  a sound and a system notification for mentions.
- **Search:** advanced filters and suggestions as you type.
- **Install:** an install prompt and the iOS "add to home screen" guide; the
  Android app and its over-the-air updates; the Electron desktop app.
- **Stream path extras** dropped with the Express code: proxying audio from another
  server, the ffmpeg "faststart" remux, a warm yt-dlp worker, stream figures in the
  admin diagnostics.

## Next up

1. Audio on the live server: YouTube refuses Railway, and WARP carries no data
   from there (log, 2026-11-28). Waiting on the owner's choice between a home
   server behind a Cloudflare Tunnel, cookies from a throwaway account, or a proxy.
2. Make yt-dlp's time limit a setting and give the quick start more room on slow
   hosts (at 0.1 CPU yt-dlp needs about 60 s against a fixed 25 s), so a free
   0.1-CPU host becomes an option again.
3. Accounts, statistics and admin to Rust (sessions, the device cookie, the local
   store, same route shapes), with a durable store so a restart keeps accounts.
   Rooms last.
4. A library store on our server, then syncing the library and settings.
5. Import into an existing playlist; a quality setting; crossfade.
6. A WebGL lens so Safari and iOS get refraction on the Now Playing sheet.
7. Android and desktop shells on `apps/web`.

## Not verified yet

- Safari, Firefox and a real phone. iOS above all: the MP4 header fix, background
  audio, sharing the Wrap-Up poster, dragging the queue by touch.
- Two real browsers with audio in one room (the second member was always scripted).
- A 1000-track import against the rate limit; Spotify short links.
- The reveal animation by eye (headless screenshots show the end state).
- Known and unfixed: a pause the system forces (a call, another app taking the
  audio) leaves the player showing "playing", because the store only believes pauses
  it asked for.

## Log

Newest last. One entry per milestone or owner request.

- 2026-11-27 — Forked from Aurora, reviewed, plan approved. New web app in
  `apps/web` with the glass engine refracting in Chromium; the app shell and charts.
- 2026-11-27 — Rust server as the front door; agent docs and skills.
- 2026-11-27 — Milestone 1, core listening: home, search, charts, artist, library,
  player, lyrics, queue, shortcuts.
- 2026-11-27 — Milestone 2: lyrics in Rust, installable app, local accounts.
- 2026-11-27 — Milestone 3: charts in Rust (rustypipe), themes, settings, sleep timer,
  autoplay, session restore, library export.
- 2026-11-28 — Milestone 4: search, artists and radio in Rust.
- 2026-11-28 — Milestone 5: Listen Together.
- 2026-11-28 — Milestone 6: offline downloads.
- 2026-11-28 — Milestone 7: room suggestions with notes, mentions, queue reordering.
- 2026-11-28 — Milestone 8: clearer glass with a clarity slider, full-width desktop
  layout, profile pictures, play statistics.
- 2026-11-28 — Milestone 9: the stream path in Rust, first audio in 0.4 s.
- 2026-11-28 — Owner's glass defaults and a rebuilt Glass Lab.
- 2026-11-28 — Milestone 10: personalised suggestions and playlist import in Rust.
- 2026-11-28 — Milestone 11: admin area, announcements, Wrap-Up.
- 2026-11-28 — Accents that show, wallpapers, six schemes, previews in Settings.
- 2026-11-28 — Chill mode.
- 2026-11-28 — **Public release as Musify.** The project is renamed from Aurora to
  Musify everywhere (the aurora lighting keeps its name), and published as
  `huuunleashed/Musify` from a fresh history, with credit to Aurora. Removed: the
  legacy `frontend/` and `desktop/` trees, Aurora's deployment files, workflows and
  environment values, stale guides and screenshots. Added: cross-site deployment
  (`VITE_SERVER_ORIGIN`, `VITE_BASE`, cookies and CORS for it, trusted proxies), a
  Docker image for a Hugging Face Space, workflows for checks, Pages and the Space,
  Express tests in `npm run check`, and new docs (`README.md`, `AGENTS.md`,
  `ARCHITECTURE.md`, `DEPLOY.md`, this file), README screenshots, and a Musify app
  icon in place of Aurora's logo. Local data under the old `aurora.*` names is
  carried over on first load (`lib/formerNames.ts`, `app/carryOver.ts`), and library
  files exported as Aurora still import.
  - Verified: `npm run check` (293 web, 6 Express, 167 Rust tests); smoke test
    25/25; the carry-over in a fresh headless Chrome with seeded old databases
    (rows, indexes, audio blobs, settings, old databases removed); the Pages build
    served under `/Musify/` from another origin (data, deep links, sign-in restored
    from the cookie after a reload, playback, service worker active); the Docker
    image built and run locally (health, charts, the app, CORS for the Pages
    origin, audio, user 1000).
  - Not verified: the real GitHub Pages and Hugging Face deployments (waiting on
    the owner's Hugging Face account), a truly cross-site cookie (local origins are
    all one site), the proxy hop count on Hugging Face.
- 2026-11-28 — **Server on Railway, not Hugging Face.** Hugging Face now charges for
  Docker Spaces. Render's and Koyeb's free tiers were measured with the image at
  their limits (0.1 CPU, 512 MB): memory fits (380 MB peak), but yt-dlp needs about
  60 s against the server's 25 s, so songs stop after their first minute. The owner
  chose Railway (Hobby plan, a small overage accepted). `deploy/start.sh` now takes
  the host's `PORT` for the Rust server and keeps Express on a private 4001; the
  Space workflow and README are gone. Railway: project `musify`, Singapore, one
  replica, sleeps when idle, health check `/api/health`, a volume at `/data`,
  `RAILWAY_RUN_UID=0`, deploys from `main` on server paths. Pages now builds with
  `SERVER_ORIGIN` set to the Railway address.
  - Verified live: health, charts, search, the app and its deep links at the
    Railway address, CORS with credentials for the Pages origin, the Pages build
    carrying the server address.
  - **Audio does not work on Railway**: YouTube answers both the quick start and
    yt-dlp with "Sign in to confirm you're not a bot" (an IP block).
  - `ADMIN_PASSWORD` is the owner's to set; until then the admin cannot sign in.
- 2026-11-28 — **Cloudflare WARP in the container** (owner approved), to get past
  YouTube's block. `MUSIFY_WARP=1` makes `deploy/start.sh` register an anonymous
  WARP device with `wgcf` (kept in `/data/warp`), run it with `wireproxy` as a local
  HTTP proxy, prove it with a real request, and hand `HTTPS_PROXY`/`YTDLP_PROXY`
  to the Rust server (reqwest and rustypipe honour system proxies); otherwise it
  goes out directly. Tools pinned by version and checksum. Also: yt-dlp now asks
  as the visionOS client (`YTDLP_PLAYER_CLIENTS=visionos` in the image). With Deno
  installed it chose the TV client, whose addresses refused about half of all
  ranged requests past the start of a file, so the whole-file continuation failed
  at random; visionOS addresses served 4 of 4.
  - Verified locally (Docker): WARP up (`warp=on`, Singapore), whole songs in
    4–7 s with no refusals, the registration reused across restarts.
  - **Does not work from Railway**: Cloudflare answers the handshake, then no data
    comes back (packet sizes 1100/1200/1280, ports 2408/4500; the first try
    passed a tiny request and stalled on real ones). Turned off on the service;
    live audio is still blocked. The owner decides the next way around it.
  - Railway had no deployment trigger: setting the repository through a config
    patch does not create one, and creating one needs Railway's GitHub app to see
    the repository. Deploys go through `railway redeploy --from-source` until the
    owner grants that access.
