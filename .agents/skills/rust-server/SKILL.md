---
name: rust-server
description: Work on the Musify Rust server (apps/server, axum) or move a route from the Express server to Rust. Covers the front-door proxy design, ports, module layout and the porting procedure.
---

# Rust server

## Shape: a front door that takes over route by route

The Rust server sits in front of the original Express server. Every request reaches
Rust first. Routes Rust implements are answered there; everything else is forwarded
to Express, including the WebSocket at `/ws/rooms`, with the caller's account in
`x-musify-user` (`identity.rs`). Only rooms are left on Express. Porting a route
means adding it in Rust and deleting it from Express. When Express has no routes
left, it and the proxy are removed.

```
browser ──► Rust (MUSIFY_PORT, default 4000) ──► native routes
                         └──────────────────────► Express (MUSIFY_LEGACY_URL, default http://127.0.0.1:4001)
```

## Configuration (environment; `apps/server/.env` is loaded if present, see `.env.example`)

| Variable | Default | Meaning |
| --- | --- | --- |
| `MUSIFY_PORT` | `4000` | Port Rust listens on. |
| `MUSIFY_HOST` | `127.0.0.1` | Bind address. |
| `MUSIFY_LEGACY_URL` | `http://127.0.0.1:4001` | Express server to forward unported routes to. |
| `MUSIFY_WEB_DIST` | `../web/dist` | Built web app to serve, with SPA fallback. |
| `MUSIFY_DATA_DIR` | the system temp folder, `musify-server` | The server's own files: YouTube client cache, yt-dlp cache, audio (`audio/`). |
| `SEARCH_CACHE_TTL` | `600` | Seconds searches, radios and suggestion leads are kept. |
| `AUDIO_CACHE_MAX_MB` | `4096` | Audio kept on disk; the least recently played tracks go first. The container sets 3000. |
| `YTDLP_CONCURRENCY` | `4` | yt-dlp lookups at once, 1 to 16. Work ahead may hold half (`stream/priority.rs`). |
| `YTDLP_PATH` | first `yt-dlp` on `PATH` | The yt-dlp binary. **Needed**: without it most tracks stop after their first minute. |
| `YTDLP_COOKIES`, `YTDLP_PROXY`, `YTDLP_PLAYER_CLIENTS`, `YTDLP_COOKIE_CLIENTS`, `POT_PROVIDER_URL` | unset | Passed to yt-dlp when YouTube starts refusing the server; together they make the ways to ask (see the audio notes below). The container sets `YTDLP_PLAYER_CLIENTS=visionos`: with Deno installed yt-dlp picks the TV client, whose addresses refuse about half of all ranged requests past the start of a file (measured), which breaks the whole-file continuation. |
| `HTTPS_PROXY`, `NO_PROXY` | unset | Honoured by every reqwest client here and by rustypipe (system proxies are on by default; keep it that way, never call `no_proxy()`). The container points them at Cloudflare WARP when `MUSIFY_WARP=1`, so resolving and downloading a track share one address. |
| `MUSIFY_TRUSTED_PROXIES` | `0` | Proxies in front of the server. Rate limits take the client address from that many entries from the end of `X-Forwarded-For`; at 0 the header is ignored. |
| `CORS_ORIGIN` | unset | Extra origins allowed with credentials, comma-separated. Localhost and the Capacitor schemes are always allowed. |
| `MUSIFY_DB_PATH` | `apps/server/data/musify.db` (from `CARGO_MANIFEST_DIR`) | The SQLite database. **Set it in any deployment**: the default is the build folder. |
| `ADMIN_USERNAME`, `ADMIN_PASSWORD` | `admin`, unset | The owner account. With a password set it signs in with it and cannot change it in the app. |
| `ADMIN_DATA_DIR`, `AVATARS_DIR` | `backend/data`, `…/avatars` | Express's old store, imported once. |
| `SMTP_USER`, `SMTP_PASS`, `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURE`, `SMTP_FROM` | unset (Gmail on 465) | Mail for reset codes. Without user and password, reset is off. |
| `MUSIFY_MAIL` | unset | `log` writes letters to the log instead of sending them. Use it locally. |

The web dev server chooses its API target with `MUSIFY_BACKEND_PORT`.

## Layout (`apps/server/src`)

| File | Role |
| --- | --- |
| `main.rs` | Startup, router assembly, security headers, graceful shutdown. |
| `db.rs` | The SQLite connection (one, behind a mutex, used through `Db::run` on a blocking thread) and the migrations (`MIGRATIONS`, numbered by `user_version`). |
| `accounts/` | Accounts: `store.rs` (all SQL), `model.rs` (rows and validation), `password.rs` (Argon2id, Express's scrypt), `token.rs` (access tokens, the device cookie), `mod.rs` (`Accounts`, sign-in, the `Caller`/`AdminCaller` extractors), `reset.rs` + `mail.rs`, `notices.rs`, `conclude.rs` (the yearly summary and its notices), `clock.rs` (UTC+7), `import.rs` (Express's store, once). |
| `identity.rs` | Puts the verified caller into `x-musify-user` for Express and strips a client's copy. |
| `system.rs` | Host health (sysinfo), sampled every 10 s. |
| `error.rs`, `extract.rs` | `ApiError` (`{ error, code }` + `Retry-After`); `JsonBody`, which takes an empty body as the default. |
| `config.rs` | Environment parsing. |
| `proxy.rs` | Forwarding to Express: streaming bodies, hop-by-hop headers, WebSocket upgrade tunnel. |
| `rate_limit.rs` | Per-IP fixed window, matching the Express limits. Pure core, tested. |
| `routes/` | Native routes, one module per area: `health`, `lyrics`, `charts`, `search` (search + artists), `recommend` (radio + personalised), `import`, `stream` (stream + resolve), `auth`, `me` (own account, sync, pictures, plays, notices), `admin`. |
| `recommend.rs` | Personalised suggestions: taste → plan → leads → blend. Blend is pure and tested. |
| `import.rs` | Playlist import: link parsing, YouTube through `ListSource`, Spotify embed parsing. Pure apart from `from_youtube`. |
| `stream/` | Audio. `format` (which encoding a listener gets), `resolver` (where it is on the CDN: the `AudioResolver` trait, InnerTube and yt-dlp behind it), `priority` (yt-dlp's slots: plays before work ahead), `cache` (the file on disk, readable while it downloads, LRU), `mp4` (header fix for Apple devices), `range` (the `Range` header), `mod.rs` (the cache's source: joins the two addresses). |
| `../examples/player_spike.rs` | Probes what the CDN serves from an InnerTube address. Run it when streams start failing. |
| `../examples/list_probe.rs` | Asks each of rustypipe's playlist readers about a list id. Run it when imports start failing. |
| `search/` | Search flow (`mod.rs`) and the relevance ranker (`rank.rs`). |
| `artist.rs` | Artist profile and resolve-by-name. |
| `ytmusic.rs` | YouTube Music source: the `MusicSource` trait, the rustypipe client behind it, and shaping helpers (thumbnails, durations, credits). |
| `charts.rs` | Chart regions and the playlist-then-search fallback logic. |
| `lyrics/` | lrclib lookup: title variants, candidate scoring, search passes. |
| `cache.rs` | TTL cache with a capacity bound. |
| `cors.rs` | Origin allow-list, mirroring Express, and the same-origin check for cookie routes. |
| `../scripts/smoke.mjs` | End-to-end check against the running stack. Run it after any proxy or routing change. |

## Rules

- **Match the contract first.** A ported route returns what `docs/api-contract.md`
  says, byte-compatible where the client depends on it. Document the shape before
  porting (`api-contract` skill). Redesign later, as a separate contract change.
- **Do not double-apply cross-cutting behaviour.** While a route is proxied,
  Express still does its own CORS, compression and rate limiting. Rust applies
  those layers to native routes only, and removes the Express copy when the last
  route that needs it has moved.
- **Never buffer audio.** Stream bodies through; never compress `/api/stream`.
  It is on its own router in `main.rs` (`media`), without compression and
  without the rate limit: a listener scrubbing must not be throttled.
- **YouTube is behind a trait.** Metadata (charts, search, artists, recommendations)
  goes through `MusicSource` in `ytmusic.rs`, implemented with the `rustypipe` crate
  (decided by spike: same data as youtubei.js, no Node sidecar needed). Route logic
  takes `&impl MusicSource` and is tested with a fake. Audio addresses go through
  `AudioResolver` in `stream/resolver.rs` the same way.
- **A port may improve data, never shape.** Charts from rustypipe carry durations
  and artist credits Express lacked. That is fine and goes in the contract; changing
  field names, order or status codes is not.
- **Pure logic is unit-tested** (`#[cfg(test)]` in the module). Handlers stay thin.
- Errors to clients are JSON `{ "error": string }` (plus `code` where the client
  branches on it) with the same statuses Express used: return `ApiError`. Log the
  cause server-side with `tracing`; do not leak internals.
- **Database work goes through `Db::run`** with plain functions from
  `accounts/store.rs`; never hold the connection across an `.await`. A schema change
  is a new entry at the end of `MIGRATIONS`, never an edit to an old one.

## Porting a route

1. Write its contract from the Express source; verify against the running server.
2. Implement it in `routes/<area>.rs`; register it in `main.rs` ahead of the proxy
   fallback.
3. Compare old and new responses for the same requests (status, headers that
   matter, body). Keep the comparison as a test where practical.
4. Delete the Express route and any `lib/` code only it used.
5. Update the contract's status column and the progress log.

Order so far: health and static files, lyrics, charts, search and artists,
recommendations, the stream path, personalised recommendations, playlist import,
accounts with statistics, announcements, Conclude and admin. Left: rooms and the
WebSocket, then removing Express and the proxy.

## What porting lyrics taught

- **Compare bytes, not just meaning.** `scripts/compare-lyrics.mjs` asks both servers
  the same questions. It caught JSON keys in a different order: `json!(value)` sorts
  keys alphabetically, serialising the struct keeps declaration order. Return typed
  `Json<T>` for anything the contract describes. Copy that script for the next route.
- **Upstream timing makes comparisons flaky.** One case differed only because one
  server's first upstream call timed out. Re-run before concluding there is a bug.
- An iterator built from borrowing closures cannot be held across an `.await` in a
  handler ("implementation of FnOnce is not general enough"). Collect into a `Vec`.
- JS `\b` is ASCII-only; in the `regex` crate write `(?-u:\b)` to match it.
- `reqwest` 0.13: TLS feature is `rustls`, and `.query()` needs the `query` feature.
- On Windows a running server locks its binary. Build with a separate
  `CARGO_TARGET_DIR` if needed. Stop only a process you started, by PID.
- Native routes get rate limiting, compression, CORS and the `x-musify-served-by`
  header from the layers on the `native` router in `main.rs`. Add new routes there.

## What porting search taught

- **Ranked results cannot be byte-compared.** Use a side-by-side script
  (`scripts/compare-search.mjs`) that fails on shape differences and prints the top
  result and leading tracks for a set of real queries; judge the content by eye.
- **Ask the source for the right country.** With the client default (US) Vietnamese
  queries ranked visibly worse than Express; `.country(Country::Vn)` fixed most of it.
- **Check what a deleted function still feeds.** `getRecommendations` in Express
  looked unused after its route moved, but the personalised endpoint calls it. Grep
  for callers inside the same file, not only imports.
- **The Express sources use CRLF line endings.** Text edits that match `\n}\n` or a
  multi-line block silently miss. Match `\r?\n`, and run `node --check` on every
  Express file you touch — a broken one takes the whole legacy server down, and the
  smoke test then fails everywhere at once.
- State that must survive between requests for one query (loaded pages, the
  upstream cursor) sits behind an async lock per query; that lock is also what
  stops two concurrent requests fetching the same upstream page.

## How audio is fetched, and why

Volume normalization uses FFmpeg on `PATH` (installed by the Dockerfile).
`stream/loudness.rs` waits for a complete cache file before measuring, on a
bounded background worker. A `/loudness/:id` response with null is normal until
that scan finishes. Use an isolated database as well as an isolated cache when
testing first plays, since SQLite retains the measurement after eviction.

Measured on 2026-11-28; YouTube changes this side often, so measure again
(`cargo run --example player_spike -- <video id>…`) before trusting it.

- **InnerTube (rustypipe, iOS client)** gives an address in 0.2 s. For most tracks
  the CDN serves only the opening from it: a range is refused (403) if it ends
  more than about **65 seconds** into the audio — seconds, not bytes, whatever
  the encoding. Whole-file and open-ended requests are refused outright. A few
  tracks are served in full. The other client types fail in rustypipe 0.11.4
  (signature deobfuscation is out of date).
- **yt-dlp** takes 4–8 s and gives an address that serves the whole file to one
  open-ended request.
- So a track **starts from the quick address** (40 s worth of bytes by average
  bitrate; a quarter of that if refused, since a quiet opening packs more seconds
  into the same bytes) while yt-dlp runs, and **continues from yt-dlp's address**.
  yt-dlp is asked for the same `itag` (`-f "<itag>/<usual selector>"`), and the
  join is checked: same total size and content type, or the download stops and
  the track is fetched from one address next time (`never_joins_two_different_files`).
  Joined files were compared byte for byte with a direct yt-dlp download.
- Do not force a yt-dlp player client unless you have to. Express forced
  `web_embedded`, which failed here and fell back to a muxed video file five
  times the size.
- **Three ways to ask yt-dlp, with failover** (`ways` and `order` in
  `resolver.rs`): `YTDLP_PLAYER_CLIENTS` without cookies, `web_music` without
  cookies (with a token provider), then `YTDLP_COOKIE_CLIENTS` with the cookies.
  YouTube refusing a way once or the CDN refusing its addresses twice in a row
  sets it aside for 15 minutes. Why: on 2026-12-02 and
  -03 every song stopped after its quick opening, the CDN refusing the cookie
  way's addresses at the join four times in a row, while by hand an hour later
  every way worked. One way retried is the same failure four times.
- **A failover answer must fit** (`ResolvedAudio::fits`): audio only, and the
  encoding (`itag`) the quick opening began. Otherwise the next way is asked and
  the poor answer kept only as a last resort; a way that offers only a video file
  is set aside. On 2026-12-05 `visionos` was bot-checked, `web_music` without
  cookies got no PO token (bgutil: "BotGuard challenges could not be obtained")
  and offered only format 18, a 360p video; the server took it, the join with the
  Opus opening was refused as a different file, and songs stopped after a few
  seconds. The cookie way, signed out, still had every audio format.
- **A matching format can still be refused.** `WholeFile` keeps a second file
  seen before a match. After two CDN refusals the download uses it for the last
  attempt. A different encoding must start at byte zero. The next download
  consumes the saved address once, even if a different client asks first.
  Keep the refusal count across this switch and the cache's reopens. The cache
  can drop a join future after 25 s, so await running lookups by reference.
  Test with the local fake CDN in `stream/mod.rs`. Never log the signed URLs.
- **Cold starts without a network:** rustypipe 0.11.4 unwraps a failed
  visitor-data request. The quick lookup catches that panic so the whole-file
  lookup can still run. The panic hook still writes to stderr. Check the next
  log lines for `quick resolver panicked` and the whole-file result.
- In the container there is no Python; read yt-dlp's format table with `-F`.
- **With signed-in cookies, ask as `web_music,web_creator` with PO tokens**
  (`deploy/start.sh`; the image runs bgutil on 127.0.0.1:4416). A signed-in
  session makes yt-dlp skip `visionos` (it takes no cookies), the web clients are
  SABR-only, and `tv_samsung`'s files stop after a minute; `web_music` and
  `web_creator` with a token were served to the end (Railway, 2026-11-29).
  Earlier, with cookies that were not signed in: given cookies, yt-dlp switches to
  `tv_samsung`, `web_embedded` and `web`. On Railway (2026-11-29) `tv_samsung`
  gave format 251 whose address the CDN refused at 80 % of the file (403), so songs
  stopped when the quick opening ran out; `web`, `web_safari`, `mweb`, `tv` gave no
  address at all; `visionos` with the same cookies was served to the end. The
  server logs this only as "audio download failed" with the generic CDN message
  in older builds. Current builds log `cdn refused the whole-file address` at
  warn with the way and offset. Check a client by asking yt-dlp for the URL
  and fetching a range near the end of the file, inside the container
  (`railway ssh --service musify -i ~/.ssh/railway_musify`).
- **"YouTube đang từ chối máy chủ này" is YouTube's bot check** ("Sign in to
  confirm you're not a bot"), now logged at warn as "yt-dlp was refused" with the
  reason. Cookies only get past it if they are a signed-in session: check inside
  the container that youtube.com answers `"LOGGED_IN":true` with them (curl
  `-b` the cookie file, grep the page), and that the file has `SID`,
  `__Secure-1PSID` and `LOGIN_INFO`. Print names and flags only, never values.
- **When InnerTube refuses the server** (a bot check comes as `IpBan`), the quick
  lookup is skipped for ten minutes (`Pause` in `resolver.rs`, logged once at
  info): the refusal takes about a second, and every play waited for it before
  yt-dlp was asked. The log line `innertube refuses this server` says when.
- **Plays go first.** yt-dlp has `YTDLP_CONCURRENCY` slots (4); `/resolve` and
  `/stream?ahead=1` (the next track, downloads) may hold half of them. Opening a
  track with `Need::Now` that is downloading ahead raises its `Urgency`, which
  lets a lookup still waiting for the ahead share through at once. Every lookup
  logs `yt-dlp lookup` at info with `queued_ms` and `ms`; every open logs which
  address it came from and how long it took.
- **The image uses yt-dlp's unpacked build** (`yt-dlp_linux.zip`, linked from
  `/usr/local/bin/yt-dlp`): it starts in 0.38 s against 0.75 s for the one-file
  build, and loads the bgutil plugin the same way (measured in Docker,
  2026-11-29). A resolve with cookies and a token takes 4.5–5 s on Railway.
- A request for any container is served from the AAC (`m4a_`) copy when there is
  no copy of its own (`cache_keys`); never the other way, since the other copy
  may be Opus, which Apple devices cannot play.
- The source logic is tested against a fake CDN (an axum server on a free port)
  and a scripted resolver in `stream/mod.rs`; add a case there for every new
  rule about what the CDN accepts.
- The cache keeps an index in memory. It checks the file is still on disk each
  time it hands one out, because the default data folder is the temp folder and
  cleaners empty it.
- To test an uncached track, delete its `<key>.bin` and `<key>.json` from
  `<data dir>/audio`; the server notices and fetches it again.

## What porting import taught

- **rustypipe's readers age at different speeds.** In 0.11.4 the plain
  `playlist()` broke on YouTube's response while `music_playlist()` still
  worked; "RD…" lists open with neither and only as a queue (`music_radio`).
  `ListSource::video_list` tries them in that order. Probe before assuming.
- **Run probes with their own target dir** (`CARGO_TARGET_DIR=target/probe`)
  while the server runs: Windows locks the server's binary, not the probe's.
- **Give probes a storage dir under the temp folder**: rustypipe writes its cache
  and error reports into the working directory otherwise.

## What porting accounts taught

- **Defaults built from `CARGO_MANIFEST_DIR` point into the build folder** in a
  container. The database default did, and would have been thrown away on every
  deploy; the `Dockerfile` sets `MUSIFY_DB_PATH`. Any new path setting needs the
  same.
- **rusqlite is built with its bundled SQLite**, which needs a C compiler (already
  required by rustypipe). It has no `usize` conversions: use `i64`.
- **sysinfo 0.40**: most constructors return `Result`, and a container's real limits
  are in cgroups (`cgroup_limits`), not the host totals.
- **Identity, not tokens, crosses to Express.** Rust strips any `x-musify-user` a
  client sends before adding its own; Express binds to the loopback address so
  nothing else can reach it. Keep both when changing the proxy or the container.
- **Cookie routes need a CSRF guard** because the cookie is `SameSite=None`:
  `X-Requested-With` plus an allowed or same origin (`routes/auth.rs`).
- **Express's data imports once** and is marked done in `meta`; delete the database
  to run the import again on a copy.

## Logging

Request tracing records the method and the **path**, never the query string: room
sockets authenticate with a token in the query (`/ws/rooms?token=…`), and other
routes may follow. Keep it that way when adding spans or log lines.

## Toolchain notes

- Installed with rustup; the default toolchain on the owner's Windows machine is
  `stable-x86_64-pc-windows-gnu` (no Visual Studio build tools present).
- In shells opened before the install, cargo is at `~/.cargo/bin`.
- Crate APIs move. When something does not compile the way you remember, read the
  crate's current docs rather than guessing.
