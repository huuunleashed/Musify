---
name: rust-server
description: Work on the Musify Rust server (apps/server, axum) or move a route from the Express server to Rust. Covers the front-door proxy design, ports, module layout and the porting procedure.
---

# Rust server

## Shape: a front door that takes over route by route

The Rust server sits in front of the original Express server. Every request reaches
Rust first. Routes Rust implements are answered there; everything else is forwarded
to Express untouched, including the WebSocket at `/ws/rooms`. Porting a route means adding it in Rust and deleting it from Express.
When Express has no routes left, it and the proxy are removed.

```
browser ──► Rust (MUSIFY_PORT, default 4000) ──► native routes
                         └──────────────────────► Express (MUSIFY_LEGACY_URL, default http://127.0.0.1:4001)
```

## Configuration (environment, `.env` in `apps/server` is loaded if present)

| Variable | Default | Meaning |
| --- | --- | --- |
| `MUSIFY_PORT` | `4000` | Port Rust listens on. |
| `MUSIFY_HOST` | `127.0.0.1` | Bind address. |
| `MUSIFY_LEGACY_URL` | `http://127.0.0.1:4001` | Express server to forward unported routes to. |
| `MUSIFY_WEB_DIST` | `../web/dist` | Built web app to serve, with SPA fallback. |
| `MUSIFY_DATA_DIR` | the system temp folder, `musify-server` | The server's own files: YouTube client cache, yt-dlp cache, audio (`audio/`). |
| `SEARCH_CACHE_TTL` | `600` | Seconds searches, radios and suggestion leads are kept. |
| `AUDIO_CACHE_MAX_MB` | `4096` | Audio kept on disk; the least recently played tracks go first. |
| `YTDLP_PATH` | first `yt-dlp` on `PATH` | The yt-dlp binary. **Needed**: without it most tracks stop after their first minute. |
| `YTDLP_COOKIES`, `YTDLP_PROXY`, `YTDLP_PLAYER_CLIENTS`, `POT_PROVIDER_URL` | unset | Passed to yt-dlp when YouTube starts refusing the server. The container sets `YTDLP_PLAYER_CLIENTS=visionos`: with Deno installed yt-dlp picks the TV client, whose addresses refuse about half of all ranged requests past the start of a file (measured), which breaks the whole-file continuation. |
| `HTTPS_PROXY`, `NO_PROXY` | unset | Honoured by every reqwest client here and by rustypipe (system proxies are on by default; keep it that way, never call `no_proxy()`). The container points them at Cloudflare WARP when `MUSIFY_WARP=1`, so resolving and downloading a track share one address. |
| `MUSIFY_TRUSTED_PROXIES` | `0` | Proxies in front of the server. Rate limits take the client address from that many entries from the end of `X-Forwarded-For`; at 0 the header is ignored. |
| `CORS_ORIGIN` | unset | Extra origins allowed with credentials, comma-separated. Localhost and the Capacitor schemes are always allowed. |

The web dev server chooses its API target with `MUSIFY_BACKEND_PORT`.

## Layout (`apps/server/src`)

| File | Role |
| --- | --- |
| `main.rs` | Startup, router assembly, graceful shutdown. |
| `config.rs` | Environment parsing. |
| `proxy.rs` | Forwarding to Express: streaming bodies, hop-by-hop headers, WebSocket upgrade tunnel. |
| `rate_limit.rs` | Per-IP fixed window, matching the Express limits. Pure core, tested. |
| `routes/` | Native routes, one module per area. Today: `health`, `lyrics`, `charts`, `search` (search + artists), `recommend` (radio + personalised), `import`, `stream` (stream + resolve), `admin` (audio figures; Express decides who is an admin via `LegacyProxy::ask`). |
| `recommend.rs` | Personalised suggestions: taste → plan → leads → blend. Blend is pure and tested. |
| `import.rs` | Playlist import: link parsing, YouTube through `ListSource`, Spotify embed parsing. Pure apart from `from_youtube`. |
| `stream/` | Audio. `format` (which encoding a listener gets), `resolver` (where it is on the CDN: the `AudioResolver` trait, InnerTube and yt-dlp behind it), `cache` (the file on disk, readable while it downloads, LRU), `mp4` (header fix for Apple devices), `range` (the `Range` header), `mod.rs` (the cache's source: joins the two addresses). |
| `../examples/player_spike.rs` | Probes what the CDN serves from an InnerTube address. Run it when streams start failing. |
| `../examples/list_probe.rs` | Asks each of rustypipe's playlist readers about a list id. Run it when imports start failing. |
| `search/` | Search flow (`mod.rs`) and the relevance ranker (`rank.rs`). |
| `artist.rs` | Artist profile and resolve-by-name. |
| `ytmusic.rs` | YouTube Music source: the `MusicSource` trait, the rustypipe client behind it, and shaping helpers (thumbnails, durations, credits). |
| `charts.rs` | Chart regions and the playlist-then-search fallback logic. |
| `lyrics/` | lrclib lookup: title variants, candidate scoring, search passes. |
| `cache.rs` | TTL cache with a capacity bound. |
| `cors.rs` | Origin allow-list for native routes, mirroring Express. |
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
- Errors to clients are JSON `{ "error": string }` with the same statuses Express
  used. Log the cause server-side with `tracing`; do not leak internals.

## Porting a route

1. Write its contract from the Express source; verify against the running server.
2. Implement it in `routes/<area>.rs`; register it in `main.rs` ahead of the proxy
   fallback.
3. Compare old and new responses for the same requests (status, headers that
   matter, body). Keep the comparison as a test where practical.
4. Delete the Express route and any `lib/` code only it used.
5. Update the contract's status column and the progress log.

Order so far: health and static files, lyrics, charts, search and artists,
recommendations, the stream path, personalised recommendations, playlist import.
Left: accounts, statistics and admin, rooms and the WebSocket last.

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
- On Windows the running server locks its binary: stop it before `cargo build`
  (`taskkill /IM musify-server.exe /F`), then start it again.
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
