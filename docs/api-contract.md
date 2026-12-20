# Musify API contract

What the server exposes today. The Rust server (`apps/server`) answers everything
but Listen Together, which Express (`backend/src`) still serves behind it. A route
moved to Rust keeps its Express shape unless a difference is written down here. All
HTTP routes live under `/api`; errors are JSON `{ "error": string }` with a non-2xx
status, sometimes with a `code` to branch on.

Every shape below was checked against the running server. Sections marked (Rust)
are answered by `apps/server`; the rest by Express through it.

## Cross-cutting behaviour

The same rules in both servers (`apps/server/src/cors.rs`, `rate_limit.rs`;
`backend/src/index.js`).

- CORS allow-list, credentials allowed: any `http`/`https` origin on `localhost` or
  `127.0.0.1`, `capacitor://localhost`, `ionic://localhost`, and the origins in
  `CORS_ORIGIN` (comma-separated). Nothing else.
- Routes answered by the Rust server add `x-musify-served-by: rust`; everything else
  is forwarded to Express, with the caller's address appended to `X-Forwarded-For`
  and the caller's account in `x-musify-user` (base64url JSON `{ id, name, email }`)
  when the request carries a valid token: Express no longer reads tokens. Whatever a
  client sent in `x-musify-user` is dropped. Express listens on the loopback address
  only.
- Rate limit: 600 requests / 60 s per client on `/api`, excluding `OPTIONS`,
  `/api/stream*` and `/api/health`. Over the limit → `429` with `Retry-After`. The
  client is the connection's address unless proxies are trusted
  (`MUSIFY_TRUSTED_PROXIES` for Rust, `TRUST_PROXY` for Express, which also counts
  Rust); then it is read from that far back in `X-Forwarded-For`.
- The device cookie (`Path=/api; HttpOnly; Secure; SameSite=None; Partitioned`) works
  when the web app is on another site, as on GitHub Pages.
- `X-Content-Type-Options: nosniff` and `Referrer-Policy: strict-origin-when-cross-origin`
  on everything Rust answers.
- Compression on everything except `/api/stream*` (it breaks Range requests).
  Audio is served by Rust on a router of its own that has neither layer.
- When a web build exists the server also serves it (`apps/web/dist`) with an
  `index.html` fallback for client-side routes.

## Catalogue and playback

| Method | Path | Notes | Status |
| --- | --- | --- | --- |
| GET | `/health` | Liveness | verified |
| GET | `/charts` | `region`, `limit` (5–100, default 30), `refresh` | verified · **served by Rust** |
| GET | `/search` | `q` (required), `limit` 1–50 (default 20), `offset` 0–10000 | verified · **served by Rust** |
| GET | `/artist/resolve` | `name` (2–120 chars) | verified · **served by Rust** |
| GET | `/artist/:id` | id is 4–64 URL-safe characters | verified · **served by Rust** |
| GET | `/recommendations` | `trackId` (required), `limit` (default 25, max 50) | verified · **served by Rust** |
| GET, POST | `/recommendations/personalized` | Suggestions for a listener's taste | verified · **served by Rust** |
| GET | `/lyrics` | `title` (required), `artist`, `duration` | verified · **served by Rust** |
| GET | `/resolve/:id` | Starts fetching a track ahead of time; reports why it cannot | verified · **served by Rust** |
| GET | `/loudness/:id` | Volume correction or null while unavailable | verified · **served by Rust** |
| GET, HEAD | `/stream/:id` | Audio bytes, Range-capable. `q=low`, `fmt=m4a` | verified · **served by Rust** |
| POST | `/import/resolve` | Reads a YouTube, YouTube Music or Spotify link | verified · **served by Rust** |

### `GET /health`

```json
{ "ok": true, "status": "healthy", "server": "rust", "streamMode": "local" }
```

Express answers `{ "ok": true, "status": "healthy" }`; Rust passes that on and adds
`server` and `streamMode`. Audio is served by Rust, so `streamMode` is always
`local` (the old `upstream` and `unavailable` modes are gone). If Express is down,
Rust answers `503` with
`{ "ok": false, "status": "legacy-unreachable", "streamMode": "local", "server": "rust" }`.

### `GET /charts?region=vn&limit=30`

Regions: `vn`, `global`, `usuk`, `kr`, `cn`, `jp`. Unknown region → `400` with
`supportedRegions`. Upstream failure → `502`. Cached 30 minutes; `refresh=1` bypasses.

```json
{
  "region": "vn",
  "meta": { "id": "vn", "label": "Việt Nam", "title": "Top 100 Việt Nam", "subtitle": "…" },
  "source": {
    "channelId": "…", "channelName": "…", "playlistId": "…", "playlistTitle": "…", "official": true
  },
  "updatedAt": 1795792901697,
  "results": [
    {
      "id": "hGu7BVQy5G0",
      "title": "…",
      "artist": "…",
      "thumbnail": "https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg",
      "duration": 180,
      "durationLabel": "3:00",
      "rank": 1
    }
  ],
  "cached": false
}
```

Since the move to Rust the shape and field order are unchanged, with two deliberate
improvements in the data: `duration`/`durationLabel` are filled in for entries where
Express returned `0`/`null`, and `artist` lists every credited artist. Entries known
to be shorter than 45 s or longer than 12 min are dropped, as before.

`id` is an 11-character YouTube video id. Thumbnails are served by YouTube's CDN with
`Access-Control-Allow-Origin: *`, which the web app relies on to read artwork colours.

### `GET /search?q=…&limit=20&offset=0` (Rust)

`400 { "error": "Invalid search query, limit or offset." }` for a missing query or a
`limit`/`offset` that is not a whole number in range. `502` if YouTube cannot be reached.

```json
{
  "query": "son tung",
  "results": [
    { "id": "qHpE45b4INk", "title": "Nơi Này Có Anh", "artist": "Sơn Tùng M-TP",
      "thumbnail": "https://…=w544-h544-l90-rj", "duration": 261, "durationLabel": "4:21" }
  ],
  "topResult": { "type": "artist", "artist": { "id": "UC…", "name": "Sơn Tùng M-TP",
    "subscribers": "11,9 Tr người theo dõi", "subtitle": "Nghệ sĩ • 11,9 Tr người theo dõi",
    "thumbnail": "https://…", "description": "…", "songCount": 75 } },
  "artists": [ { "id": "UC…", "name": "…", "subscribers": "…", "subtitle": "…", "thumbnail": null } ],
  "totalResults": 41,
  "hasMore": true,
  "offset": 0,
  "limit": 20
}
```

- `topResult` is `{ "type": "artist", "artist": … }`, `{ "type": "track", "track": … }` or
  `null`. `topResult` and `artists` are only sent for `offset=0`.
- `description` and `songCount` appear only on the artist in the top slot.
- `totalResults` is how many tracks have been loaded so far for the query, not the
  size of the whole result set; use `hasMore` to decide whether to ask for more.
- `duration` is `0` and `durationLabel` `null` when unknown.
- Ranking: exact title and the real artist first, unrequested variants (karaoke,
  remix, sped up…) pushed down, repeat uploads of one recording collapsed. Results
  are requested for Vietnam.

### `GET /artist/:id` and `GET /artist/resolve?name=…` (Rust)

```json
{
  "id": "UC3muIvzjhubNpJ4Pn_0kCQw",
  "name": "Sơn Tùng M-TP",
  "description": "…",
  "subscribers": "11,9 Tr người theo dõi",
  "thumbnail": "https://…",
  "songs": [ { "id": "…", "title": "…", "artist": "…", "thumbnail": "…", "duration": 261, "durationLabel": "4:21" } ],
  "relatedArtists": [ { "id": "UC…", "name": "…", "subscribers": "…", "thumbnail": "…" } ]
}
```

`/artist/:id` → `400 { "error": "Invalid artist ID." }` for a malformed id, `502` if it
cannot be loaded. `/artist/resolve` takes a credit line ("MIN, Trúc Nhân",
"Đen - Topic"), finds the lead artist and answers `{ "artist": <profile> | null }`;
`400 { "error": "Invalid or missing artist name." }` under two characters. Profiles are
cached for at least 30 minutes. `subscribers` is display text and may be empty.

### `GET /recommendations?trackId=…&limit=25` (Rust)

`{ "trackId": "…", "cached": false, "results": [ <track>, … ] }` — what YouTube Music
would play after the track, without the track itself. `400 { "error": "Invalid or
missing trackId." }`, `502` on upstream failure. The list varies between calls
upstream; it is cached per (limit, track) for the search TTL.

### `GET|POST /recommendations/personalized` (Rust)

What a listener likes, as their device knows it, in; a shelf of suggestions out.

| GET parameter | POST field | Meaning |
| --- | --- | --- |
| `seeds` (comma-separated) | `seedTrackIds` (array) | Tracks to find more like; valid video ids, at most 5 |
| `artists` (`|`-separated) | `artists` | At most 5, 60 characters each |
| `genres` (`|`-separated) | `genres` | At most 4, 40 characters each; the app's genre names (`V-Pop`, `Rap / Hip-Hop`, …) map to fixed searches, anything else is searched as "<genre> Top Hits" |
| `exclude` (comma-separated) | `excludeIds` | Tracks already known; offered only when nothing new is left. At most 60 |
| `limit` | `limit` | 4–24, default 14 |
| `shuffleSeed` | `shuffleSeed` | Whole number 0–999999; a different one gives a different mix |
| `refresh=1` | `refresh: true` | Skip the cache |

GET is what clients use (no preflight); POST takes a JSON body and treats
anything unreadable as empty. Labels lose control characters (tabs and line
breaks count as spaces) and repeats, case-insensitively.

```json
{ "cached": false, "basis": { "artists": ["Đen"], "genres": ["V-Pop"] }, "results": [ <track>, … ] }
```

How it is made: the radio of up to three seeds, the best-known songs of one
artist and of two artists YouTube Music calls similar, and a search for one
genre, all at once; then scored (radio over similar artists over genre, higher
in its list over lower, someone new over a favourite artist, found twice over
found once), one recording once, unheard tracks first, at most two songs per
artist (four if the list would otherwise be short) and not two in a row. What
the leads found is cached by plan for the search TTL; the blend runs per
request. `cached` says whether the leads came from the cache.

`400 { "error": "At least one seed track, artist, or genre is required." }`;
`502 { "error": "Failed to fetch personalized recommendations." }` when every
lead failed (Express answered `200` with an empty list).

Differences from Express, deliberate: no duplicated tracks (Express's second
balancing pass could add a track twice); the similar-artist lead uses the
artist page's top songs rather than the full catalogue.

### `POST /import/resolve` `{ "url": "…" }` (Rust)

Reads a link to a playlist, album or track. The URL may lack `https://`;
`spotify:playlist:…` URIs work too; `spotify.link` / `spoti.fi` short links
are followed.

```json
{
  "source": "youtube" | "spotify",
  "type": "playlist" | "album" | "track",
  "name": "…",
  "cover": "https://…" | null,
  "tracks": [
    { "id": "dQw4w9WgXcQ", "title": "…", "artist": "…", "thumbnail": "…", "duration": 214, "ready": true },
    { "title": "…", "artist": "…", "duration": 179, "ready": false }
  ],
  "note": "…" | null,
  "convertUrl": "https://…" | null,
  "cached": false
}
```

- **YouTube / YouTube Music**: playlists (up to 1000 tracks; `note` says so if
  it goes on), single videos (`youtu.be`, `watch?v=`, `/shorts/`). Tracks are
  `ready`: they have an id. Read through YouTube Music first, so tracks carry
  artist credits and clean titles ("BELLAKEO" by "Peso Pluma, Anitta" where
  Express gave "BELLAKEO (Video Oficial) - Peso Pluma, Anitta" by "Peso Pluma").
  "RD…" lists (YouTube Music's curated playlists and mixes) are read as a play
  queue, which carries no name: they come back as "YouTube Playlist". A watch
  link inside a mix imports its video (Express failed); a watch link inside a
  playlist that is gone falls back to the video.
- **Spotify**: playlists, albums, tracks from the public embed page, no key
  needed. Tracks are not `ready`: the client finds each one by search. The
  embed lists at most 100 tracks; a playlist that hits that gets a `note` and
  a `convertUrl` to a converter.

`convertUrl` is always present (Express sent it for Spotify only). Answers are
cached for ten minutes by URL.

Errors, as `{ "error": "<Vietnamese text>" }`: `400` for the link itself
(empty or over 2048 characters: "Đường link không hợp lệ."; unsupported; a
playlist, video or Spotify item that is missing, private or empty); `422` when
reading failed and may work later (YouTube or Spotify unreachable, a Spotify
page that could not be read, "Spotify trả về lỗi (5xx).").

### `GET /lyrics?title=…&artist=…&duration=…` (Rust)

`title` is required (`400 { "error": "Missing \"title\" query parameter." }`).
`duration` is seconds; anything that is not a positive number is ignored.

```json
{ "synced": "[00:14.98] …\n[00:18.20] …", "plain": "…", "instrumental": false }
```

`synced` is LRC text or `null`; `plain` is text or `null`. When nothing is found the
body is JSON `null` with status `200`. Results, including misses, are cached for 24 h
keyed by lower-cased title, artist and rounded duration. Source: lrclib.net.

### `GET /loudness/:id` (Rust)

Same video id validation and listening rule as `/stream` below, including the
400 and 401 errors. Use a Bearer header. This endpoint ignores query parameters.
The normal API rate limit applies (600 requests per minute per IP).
Returns 200 with `{"gainDb":-7.3}` or `{"gainDb":null}` while unknown. A value
is an amplitude correction in dB from −24 through 0, targeting −14 LUFS and
allowing 1 dB of true peak headroom. SQLite stores the measurements by video
id. The response is not cached by HTTP. This read never starts a download.
It can schedule a scan of an existing audio file, as can `/stream` and `/resolve`.
Playback continues unchanged when measurement is pending or unavailable.

### `GET /stream/:id` and `GET /resolve/:id` (Rust)

`:id` must match `^[a-zA-Z0-9_-]{11}$`, otherwise `400 { "error": "Invalid video id." }`.

Query, both routes:

| Parameter | Values | Meaning |
| --- | --- | --- |
| `q` | `low`; anything else is best | Quality. Best is about 130 kbit/s, low 50–65 kbit/s. |
| `fmt` | `m4a` (`mp4`, `aac`); `webm` (`opus`, `auto`) | Container. Without it the `User-Agent` decides: iPhone, iPad and Safari get AAC in MP4, everything else whichever sounds best (usually Opus in WebM). |
| `t` | a session token | The listener's session, for `<audio>`, which cannot send headers. A Bearer header works too. The server never logs query strings. |
| `ahead` | `1` | `/stream` only: nobody is waiting to hear this (a download for later). When yt-dlp is busy, plays go first. `/resolve` is always treated so. |

**Who may listen.** While the server setting "listening needs an account" is on (the
default; `GET|PATCH /admin/settings`), both routes need a session, from `t` or a
Bearer header: without one they answer `401 { "error": "Đăng nhập để nghe nhạc.",
"code": "SIGN_IN_TO_LISTEN" }`. `/auth/options` tells the web app whether to ask
first.

Each (id, quality, container) is a separate file in the server's cache. A request
that takes any container is also served from the AAC copy made for an Apple
device, when there is one and no copy of its own.

**Who goes first.** Finding the whole-file address takes yt-dlp about five
seconds, and only a few lookups run at once (`YTDLP_CONCURRENCY`). Work ahead
(`/resolve`, `ahead=1`) may hold half of them; the rest are kept for plays. A
track being fetched ahead that someone then plays moves up at once.

**`GET /stream/:id`** (also `HEAD`)

| Request | Response |
| --- | --- |
| No `Range` | `200`, whole file, `Content-Length` |
| `Range: bytes=a-b`, `a-`, `-n` | `206`, `Content-Range: bytes a-b/total`, `Content-Length` |
| Range starting past the end | `416`, `Content-Range: bytes */total` |
| Several ranges, or a unit other than bytes | treated as no `Range` |

Headers on `200` and `206`: `Content-Type` (`audio/webm` or `audio/mp4`),
`Accept-Ranges: bytes`, `Cache-Control: no-store`, `X-Musify-Cache` (`disk` for a
complete file, `progressive` while it is being fetched), `X-Musify-Duration`
(seconds, two decimals, when known). Never `Content-Encoding`.

A track that is still being fetched is served as it arrives: the headers come at
once with the final size, the body follows the download, and a range that has not
arrived yet waits for it. The first bytes of a track the server has never seen
take about 0.4 s (1.3 s for the first track after a start).

Failure: `503 { "error": "<reason>" }`, with the reason in Vietnamese, fit to show:

| Reason | Text |
| --- | --- |
| The video cannot be played (removed, private, restricted) | `Bài này không phát được trên YouTube (đã gỡ, riêng tư hoặc bị giới hạn).` |
| YouTube refuses this server | `YouTube đang từ chối máy chủ này. Thử lại sau ít phút.` |
| YouTube cannot be reached | `Không kết nối được tới YouTube. Thử lại sau giây lát.` |
| No suitable audio stream | `Không tìm thấy luồng âm thanh phù hợp cho bài này.` |
| The CDN would not serve the file | `Không tải được âm thanh từ YouTube. Thử lại sau giây lát.` |
| The download broke off | `Tải bài hát bị gián đoạn. Thử lại sau giây lát.` |
| The source went quiet for 30 s | `Nguồn phát phản hồi quá chậm. Thử lại sau giây lát.` |
| The server could not write the file | `Máy chủ không ghi được tệp âm thanh.` |
| yt-dlp is not installed and the track needs it | `Máy chủ chưa cài yt-dlp nên không tải được trọn bài.` |

A download can also fail after the response has started (the body then ends
early). The client asks `/resolve/:id` why. When the only remaining file has a
different encoding, type or size, the server stops the current response with
`Nguồn âm thanh đổi giữa chừng. Hãy phát lại bài này.` and starts the next
download from byte zero. The player can reopen the track and seek by time.

After two consecutive CDN refusals the server uses an alternate file found
during lookup, including an MP4 with video if necessary. If the opening has
already been sent, this uses the same restart as an encoding change. With no
opening sent the switch is internal. Three consecutive refusals are final,
including a refusal of the alternate file. Reopening the cache source does
not reset that count.

**`GET /resolve/:id`** starts fetching the track if need be, and answers when the
source has been found:

```json
{ "ok": true, "cached": "disk" }
{ "ok": true, "cached": "progressive", "bytesReady": 655360 }
{ "ok": true, "cached": "warming", "ext": "webm" }
{ "ok": false, "error": "Bài này không phát được trên YouTube (đã gỡ, riêng tư hoặc bị giới hạn)." }
```

`disk`: complete. `progressive`: being fetched, playable now. `warming`: this
request started it; `ext` is `webm` or `m4a`. The last is `503`. A failed
download is remembered for 20 s, before or after its first bytes: asking why, or
the browser asking for the rest of the file, gets the reason at once and does not
start another attempt (each one asks YouTube again); after that, asking starts
one. The exception is "Nguồn âm thanh đổi giữa chừng": the next request fetches the
track from one address, so it starts at once.

The web player uses it two ways: to have the next track in the queue fetched
30 s before the current one ends, and after an audio error to get the reason. If the answer is `ok`, the stream broke off
mid-way and the player picks it up again where the listener was, once per
play-through.

M4A files from YouTube are fragmented MP4 whose header states a wrong duration on
Apple devices. The server zeroes the duration fields in the first 64 KB before
any of it is served (only for a fragmented file with a valid segment index), and
holds those bytes back until it has.

### Browse: playlists, albums, moods and charts (Rust)

YouTube Music's catalogue beyond single tracks (`apps/server/src/browse.rs`,
`routes/browse.rs`). Answers are cached in memory (hours for genres and charts,
minutes for searches). Ids are letters, digits, `-` and `_`; anything else is `400`.
An id YouTube does not know is `404`; YouTube failing is `502 { "error" }`.

`<card>` is `{ id, kind: "playlist"|"album", name, subtitle, thumbnail, trackCount,
year }`; `<track>` is the search track (`/search`).

| Method | Path | Answer |
| --- | --- | --- |
| GET | `/playlist/:id` | `{ ...<card>, description, tracks: [<track>], related: [<card>] }` |
| GET | `/album/:id` | the same shape, `kind: "album"` |
| GET | `/search/collections?q=…&kind=playlists\|albums` | `{ query, results: [<card>] }` |
| GET | `/search/suggestions?q=…` | `{ suggestions: [string] }`; empty for a blank query |
| GET | `/browse/genres` | `{ moods: [<chip>], genres: [<chip>] }`, `<chip>` = `{ id, name, color: "#rrggbb" }`. Names are asked for in Vietnamese. |
| GET | `/browse/genre/:id` | `{ id, name, sections: [{ title, items: [<card>] }] }`, in Vietnamese |
| GET | `/browse/new` | `{ albums: [<card>] }`: new releases |
| GET | `/charts/overview?country=VN` | `{ country, countries: [code], top: [<track>], trending: [<track>], artists: [<artist card>], playlists: [<card>] }`. A country code that is not two letters falls back to `VN`. |

## Accounts and sessions (Rust)

Served by Rust (`apps/server/src/accounts`, `routes/auth.rs`, `routes/me.rs`) from
the SQLite database. Account answers carry `Cache-Control: no-store, private`.

**Sessions.** Signing in creates a session on the server and answers with an access
token and a device cookie:

- The **access token** goes in `Authorization: Bearer <token>`. It is opaque to the
  client and valid for a day; every request checks its session too, so signing out
  elsewhere, a password change, a suspension or deleting the account ends it at
  once. A refused token is `401`; the web app then calls `/auth/restore` once and
  retries.
- The **device cookie** `musify_device_session=<session id>.<secret>`
  (`Path=/api; Max-Age=15552000; HttpOnly; Secure; SameSite=None; Partitioned`)
  is traded for a new token by `/auth/restore`, which also renews it for 180 days.
  Only a hash of the secret is stored.
- Sessions and cookies from Express are not carried over: everyone signs in once
  after the move. Passwords are (see the carry-over below).

**The owner account** is the one named by `ADMIN_USERNAME`. It signs in with that
name (`/admin/login`) and the password in `ADMIN_PASSWORD`, or, when that is unset,
the one stored for it. It is an admin, has no e-mail address, and cannot be
deleted, demoted, suspended or given a new address. Every other account signs in
with its e-mail address.

| Method | Path | Body → answer |
| --- | --- | --- |
| POST | `/auth/login` | `{ email, password }` → `{ token, user }` + cookie. `401` "Email hoặc mật khẩu không đúng." for an unknown address and a wrong password alike; `403` with `code` `PENDING_APPROVAL`, `REJECTED` (the reason in the message) or `SUSPENDED` |
| POST | `/admin/login` | `{ username, password }` → `{ token, user }` + cookie, for the owner. `401` when wrong; `428` `ADMIN_NEEDS_SETUP` when the owner has no password at all |
| POST | `/auth/register-request` | `{ email, fullName, password, note }` → `201 { ok, status: "pending", request: { id, email, fullName, status }, message }`. `409` for a known address |
| POST | `/auth/restore` | Cookie, `X-Requested-With: XMLHttpRequest` → `{ authenticated: true, type: "local"\|"admin", token, user }` + renewed cookie, or `{ authenticated: false }` (the cookie is cleared if it was there) |
| POST | `/auth/logout` | `X-Requested-With: XMLHttpRequest`; the cookie, a Bearer token, or both → `{ ok: true }`, cookie cleared, session ended |
| GET | `/auth/options` | → `{ passwordReset: bool, listenRequiresAccount: bool }`: whether the server can send reset codes, and whether audio needs a session |
| POST | `/auth/forgot-password` | `{ email }` → `{ ok, email, expiresInSec: 600, cooldownSec: 60, message }` |
| POST | `/auth/reset-password` | `{ email, code, newPassword }` → `{ ok, message }`; every session of the account ends |

`user` is `{ id, email (null for the owner), full_name, user_name, role, created_at }`.

- **Passwords**: 8–128 characters for anything new. Hashed with Argon2id; Express's
  scrypt hashes still verify and are replaced at the next sign-in.
- **Cookie routes** (`restore`, `logout`) need `X-Requested-With: XMLHttpRequest`
  (a form on another site cannot send it) and, if an `Origin` is sent, one CORS
  allows or the server's own (`403` otherwise).
- **Limits** per client address: sign-in 15 per 15 min (both routes together),
  restore and logout 60 per 15 min, registration 10 per 15 min, reset codes 8 per
  10 min, reset attempts 15 per 10 min. Per account: 10 sign-in attempts per 15 min.
- **Password reset** answers the same whether or not the address has an account
  (unlike Express, which said "chưa được đăng ký"), keeps the same 60 s wait
  between codes for every address, and sends the letter in the background. Codes
  are six digits, last 10 minutes, allow 5 wrong tries, work once. Without SMTP
  settings the reset routes answer `503` and `/auth/options` says `false`.

### Your own account (Rust)

All need a Bearer token.

| Method | Path | Body → answer |
| --- | --- | --- |
| GET | `/me` | → `{ user, profile: { id, email, username, fullName, role, isOwner, passwordFixed, createdAt, lastSignInAt, avatarUrl } }`. `passwordFixed`: the owner's password comes from `ADMIN_PASSWORD` |
| PATCH | `/me` | `{ fullName }` (2–120 characters) → same as `GET /me` |
| POST | `/me/password` | `{ currentPassword, newPassword }` → `{ ok, endedSessions }`: every other session ends. `400` for a wrong current password; `409` for the owner when `ADMIN_PASSWORD` is set |
| DELETE | `/me` | `{ password }` → `{ ok }`, cookie cleared. Deletes the account and, with it, its sessions, plays, read receipts, picture, synced library and notices addressed to it. `400` for the owner |
| GET | `/me/sessions` | → `{ sessions: [{ id, userAgent, createdAt, lastUsedAt, current }] }`, most recently used first |
| DELETE | `/me/sessions/:id` | → `{ ok }`; `400` for the current one (sign out instead), `404` if unknown |
| DELETE | `/me/sessions` | → `{ ok, ended }`: every session but the current one |
| GET | `/me/sync/:kind?since=<revision>` | → `{ revision, data, updatedAt }` (`revision` 0 and `data` null before the first write), or `{ revision, unchanged: true }` when it is still `since` |
| PUT | `/me/sync/:kind` | `{ baseRevision, data }` → `{ revision, updatedAt }` if the stored revision is still `baseRevision`; otherwise `409 { error, code: "SYNC_CONFLICT", revision, data }` with the current copy |

Sync kinds: `library` (`{ favorites, history, playlists }`, at most 1.5 MB) and
`settings` (flat keys such as `theme.mode`, `glass.clarity`, `wallpaper.id`, at most
16 KB). The server stores any JSON object; the web app merges three ways
(`apps/web/src/sync`).

### Profile pictures (Rust)

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/avatars/:userId/meta` | Always `200`: `{ "exists": bool, "avatarUrl": "/api/avatars/<id>?v=<version>" \| null }` |
| GET | `/avatars/:userId` | The image. With the current `?v=` it is cached for a year (`immutable`), without it for five minutes; `404` when unset |
| PUT | `/profile/avatar` | Bearer. `{ "dataUrl": "data:image/webp;base64,…" }` → `{ "ok": true, "avatarUrl": "/api/avatars/<id>?v=<version>" }` |
| DELETE | `/profile/avatar` | Bearer → `{ "ok": true }` |

The picture must be WebP, JPEG or PNG by its contents (not only by what it claims),
at most 350 KB decoded; stored as its real type. Every account, the owner included,
can have one. `avatarUrl` everywhere (admin lists, the Conclude preview) is this versioned path.

### Play statistics (Rust)

`POST /stats/play` with a Bearer token, body `{ "trackId": "…", "duration": <seconds>, "title"?, "artist"?, "thumbnail"? }`
→ `{ "ok": true }`; `401` without a valid token, `400` without a `trackId`. Names
are optional (control characters dropped, 200 characters each; a thumbnail only if
it is `https://`). At most 120 plays per account per 30 minutes (`429` beyond).
Rows are kept without a cap and go when the account does. The web app calls it once
per counted play (30 s heard, or half of a short track).

`GET /me/plays?from=<ms>&to=<ms>` with a Bearer token: the caller's own plays from
`from` (inclusive) to `to` (exclusive), oldest first, at most 60 000, and what was
heard before `from`:
`{ ok, plays: [{ trackId, title, artist, thumbnail, duration, at }], earlier: { tracks:
[trackId], artists: [credit as written] } }`. Musify Conclude builds a month or a year
from it (with the period before, to compare) on any device; `earlier` tells it which
tracks and artists were new. `401` without a session.

### Announcements, as listeners get them (Rust)

| Method | Path | Answer |
| --- | --- | --- |
| GET | `/announcements/unread` | Bearer. `{ "announcements": [<notice>] }`: active, for everyone or for the caller, not yet read, newest first, at most 50. The owner gets them too now. |
| POST | `/announcements/:id/read` | Bearer. `{ "ok": true, "id" }`. Idempotent; reading someone else's notice is ignored. |
| GET | `/announcements/public` | No auth. `{ "announcements": [{ id, title, message, level, createdAt }] }`: active notices for everyone, newest 15. |

`<notice>` is `{ id, title, message, level, targetUserId, isActive, createdBy, createdAt }`;
`level` is `info` | `update` | `warning` | `urgent`. Two conventions ride in the
title (kept from Aurora, whose database fixed the levels):

- **Maintenance**: `[[maintenance]]` (or `[[maintenance:lock]]`, from Aurora) anywhere in
  the title or message. The web app shows such a notice from the public feed as a
  banner to everyone, signed in or not, and strips the tag before showing text.
- **Musify Conclude**: titles the server writes as `Musify Conclude · Tổng kết năm 2026
  của …` (`Musify Wrap-Up · …` before 2026-11-29; both are read). The web app links them
  to `/conclude?p=2026`; an all-time notice (`… · Hành trình âm nhạc của …`) gets no
  link, since Conclude has no all-time page. `/wrap-up?year=…` still redirects.

The web app asks for unread notices once a minute while visible and when it comes
back into view; the public feed every five minutes.

## Admin (Rust)

Every route needs `Authorization: Bearer <token>` of an account whose role is
`admin` (the owner is one), checked against the database on each request. No
token: `401` "Yêu cầu đăng nhập quyền Admin."; a token that ran out or was ended:
`401`; an account that is not an admin: `403`. Errors are `{ "error" }` in
Vietnamese; `404` for an unknown id.

| Method | Path | Body → answer |
| --- | --- | --- |
| GET | `/admin/dashboard` | → `{ syncedAt, summary: { totalUsers, approvedUsers, pendingRequests, rejectedRequests, totalPlays, distinctSongs, totalHours }, perUserStats: [<managed user>] }`, most plays first |
| GET | `/admin/users` | → `{ users: [<managed user>] }`, newest first |
| POST | `/admin/users` | `{ email, fullName, password, role }` → `201 { user }`, approved at once; `409` for a known address |
| PATCH | `/admin/users/:id` | any of `{ email, fullName, role, status }` → `{ user }`. Suspending or rejecting ends the account's sessions. `400` for changing the owner's role, status or address, or your own role or status |
| POST | `/admin/users/:id/password` | `{ password }` → `{ ok: true }`; the account's sessions end. `409` for the owner when `ADMIN_PASSWORD` is set |
| DELETE | `/admin/users/:id` | → `{ ok: true }`, with everything the account had. `400` for yourself and the owner |
| POST | `/admin/requests/:id/approve` | → `{ ok, user }` (also from `rejected`) |
| POST | `/admin/requests/:id/reject` | `{ reason }` (300 characters, shown to the person) → `{ ok, user }`; sessions end |
| GET | `/admin/announcements` | → `{ announcements: [<notice> + readCount, readUserIds] }`, newest first |
| POST | `/admin/announcements` | `{ title (160), message (2000), level, targetUserId: "all"\|<id> }` → `201 { announcement }`. `400` for an unknown recipient. The newest 500 are kept |
| PATCH | `/admin/announcements/:id` | any of `{ title, message, level, isActive }` → `{ announcement }` |
| DELETE | `/admin/announcements/:id` | → `{ ok: true }` |
| GET | `/admin/conclude/preview?year=2026\|all&userId=me\|<id>` | → `{ ok, report, availableUsers: [{ id, fullName, email, avatarUrl, totalPlays }] }` |
| POST | `/admin/conclude/send` | `{ year, targetUserId: "all"\|<id> }` → `201 { ok, year, sentCount, results: [{ userId, fullName, email, totalPlays, totalHours, topTrack }] }`: one `update` notice per approved account. The web app sends years only. |
| GET | `/admin/settings` | → `{ listenRequiresAccount: bool }` |
| PATCH | `/admin/settings` | `{ listenRequiresAccount }` → the same; kept in the database |
| GET | `/admin/server-health` | → see below |
| GET | `/admin/audio` | → see below |

`<managed user>` is `{ id, email, username, fullName, role, status, isOwner, note,
rejectReason, createdAt, lastSignInAt, avatarUrl, totalPlays, distinctSongs,
totalHours, lastPlayedAt }`. The owner's `email` is `null` and `username` is set;
for everyone else the reverse.

**Conclude report** (`report`, the admin preview), built from the server's plays of one account:
`{ year, periodLabel, isEmpty, user: { id, fullName, email, avatarUrl }, overview:
{ totalPlays, totalSeconds, totalMinutes, totalHours, distinctSongs, distinctArtists,
activeDays, longestStreakDays, avgPlaysPerActiveDay, firstListenAt, peakDay: { date,
plays }, peakMonth: { month, plays } }, topTracks: [{ id, title, artist, thumbnail,
duration, count, totalMinutes, sharePct, firstPlayedAt }], topArtists: [{ name,
count, totalMinutes, thumbnail, topTrackTitle, sharePct, fanPercentile }],
hourCounts[24], monthCounts[12] }`. Years, days and hours are **Vietnam time
(UTC+7)**; Express used the server's zone (UTC on Railway). Express's `timeBuckets`,
`peakPeriod` and `persona` are gone: the web app works them out from `hourCounts`.
A play with no recorded length counts as 210 s. Credits are not split: "Đen,
JustaTee" is one artist.

**Dropped with Express** (the web app used none of them): `/admin/sync` (a Supabase
backfill; the database is always current), `/admin/diagnostics`, `/admin/activity`,
`/activity/heartbeat`, `/admin/server-health/power-config`, `/admin/bootstrap` and
`/admin/bootstrap-status` (set `ADMIN_PASSWORD` instead), `/auth/device-session`
(Supabase), and the `deviceEnvelope` for native shells.

### `GET /admin/server-health` (Rust)

The host, sampled every 10 s in the background:

```json
{
  "ok": true,
  "collectedAt": "2026-11-29T08:50:12.000Z",
  "status": "warning",
  "warnings": ["CPU đang tăng cao (76.3%)"],
  "host": { "platform": "linux", "arch": "x86_64", "release": "…", "runtime": "musify-server 0.1.0", "uptimeSec": 49920 },
  "cpu": { "model": "…", "cores": 12, "usagePercent": 76.3 },
  "memory": { "totalBytes": 16958234624, "usedBytes": 13636370432, "usedPercent": 80.4 },
  "disks": [{ "mount": "/data", "totalBytes": 0, "usedBytes": 0, "usedPercent": 0 }],
  "thermals": { "available": false, "primaryTempC": null },
  "process": { "uptimeSec": 240, "rssBytes": 79900672, "schedulerLagMs": 10 },
  "history": [{ "at": 1795942212000, "cpuPercent": 76.3, "ramPercent": 80.4 }],
  "services": { "rooms": { "totalRooms": 0, "publicRooms": 0, "totalListeners": 0 } }
}
```

- `status`: `critical` at CPU ≥ 90 %, RAM ≥ 92 %, disk ≥ 92 % or 85 °C; `warning` at
  75 %, 82 %, 85 %, 75 °C (Express's thresholds).
- Memory in a container is the container's limit and use. Disks are the ones holding
  the database and the data folder.
- `schedulerLagMs`: how late the runtime woke a 2 s timer (Express reported its
  event-loop lag). `rooms` is asked of Express (`/internal/rooms/stats`, which the
  proxy never forwards) and is `null` if it did not answer in 2 s.
- Gone with Express: `power`, `energySummary`, `network`, the Node heap figures.

### `GET /admin/audio` (Rust)

What the audio side is doing.

```json
{
  "cache": { "tracks": 34, "bytes": 127598592, "maxBytes": 4294967296, "downloading": 0 },
  "ytDlp": { "found": true, "path": "C:\\…\\yt-dlp.exe", "version": "2026.11.23" },
  "dataDir": "C:\\…\\Temp\\musify-server",
  "uptimeSeconds": 371
}
```

`version` is asked of yt-dlp once per server run (it takes seconds to start) and is
`null` if it did not answer within 15 s.

### Carried over from Express

On the first start that finds Express's `admin-store.json` (in `ADMIN_DATA_DIR`) the
server imports it once and leaves the file as a backup: accounts with their ids,
statuses and password hashes; plays; announcements and read receipts; pictures
from `AVATARS_DIR`; and the admin password set through Express's first-run screen,
if `ADMIN_PASSWORD` is not set. Plays and reads of the old admin account
(`admin:<name>`) go to the owner. Rows that point at accounts that do not exist,
or addresses already taken, are skipped and counted in the log.

## Listen Together

Served by Express (`routes/rooms.js`, `lib/roomManager.js`), reached through the
Rust front door: the HTTP routes are proxied and `/ws/rooms` is tunnelled. Rust
checks the token (Bearer, or `token` in the socket's query) and tells Express who
the caller is in `x-musify-user`; Express never sees a token it has to trust. Client:
`apps/web/src/rooms/` (`protocol.ts` is the typed form of everything below).

Rooms live in the Express process's memory and are gone when it restarts.

| Limit | Value |
| --- | --- |
| Rooms on the server | 50 |
| Rooms one account can host | 1 |
| Members in a room | 30 |
| Shared queue | 500 tracks, no duplicates |
| Suggestions waiting | 50 |
| History kept | 50 plays |
| Chat kept | 80 lines of at most 300 characters; 5 lines per member per 10 s |
| Empty room | deleted after 3 minutes |
| Host gone | after 30 s the member who joined earliest becomes host |

A room code is `AUR-` plus three characters, usually digits (`AUR-839`). The server
accepts `aur839` and `839` for it.

### HTTP

| Method | Path | Auth | Answer |
| --- | --- | --- | --- |
| GET | `/rooms` | none | `{ "rooms": [<summary>], "serverNow": <ms> }` — public rooms only, busiest first |
| GET | `/rooms/:code` | none | `{ "room": <summary>, "serverNow" }`, private rooms included; `404 { "error" }` once closed |
| POST | `/rooms` | Bearer | `201 { "code", "room": <summary> }` |
| DELETE | `/rooms/:code` | Bearer, host | `{ "ok": true, "code" }`; `401`, `403` (not the host), `404` |

`POST /rooms` body, all optional: `name` (80 chars; default "Phòng của <host>"),
`isPublic` (default true), `allowGuestControl` (default false),
`requireApprovalForRequests` (default true), `displayName`, `avatarUrl`,
`initialTrack` (a track; becomes the room's paused first track).
Errors: `401 { "error" }` without a valid session; `409 { "error", "existingCode" }`
when the caller already hosts a room (the client re-enters that room); `429` at the
room limit.

```json
{
  "code": "AUR-572", "name": "Tối thứ bảy", "isPublic": true,
  "allowGuestControl": false, "requireApprovalForRequests": true,
  "hostUserId": "…", "hostName": "…", "hostAvatarUrl": null,
  "memberCount": 2, "membersPreview": [ { "id": "…", "name": "…", "avatarUrl": null } ],
  "track": { "id": "qHpE45b4INk", "title": "…", "artist": "…", "thumbnail": "…", "duration": 261 },
  "isPlaying": true, "createdAt": 1795809694178
}
```

A room track is `{ id, title, artist, thumbnail, duration }` with `thumbnail` `""`
and `duration` `0` when unknown (the HTTP API uses `null` for both).

### Socket

`ws(s)://<host>/ws/rooms?code=<code>&token=<session token>&name=<display name>&avatar=<url>`

`name` and `avatar` are optional. Before the upgrade the server answers `400` (no
code), `401` (token not accepted) or `403` (origin not allowed). After it, a room
that does not exist or is full gets `room:error` with `fatal: true` and close code
`4004`; `4004` is also the close code when the room is ended.

Every frame is JSON `{ "event": "<name>", "data": { … } }`.

**Client → server**

| Event | Data | Who | Effect |
| --- | --- | --- | --- |
| `ping` | — | anyone | `pong { serverNow }` to the sender |
| `playback:update` | `track` (or null), `isPlaying`, `positionSec`, `forceSeek?` | host; anyone if `allowGuestControl` | Sets the room's playback, stamps it with the server clock, sends `room:sync` to every other socket. A new track at the head of the queue is removed from it; a new track is added to the history. |
| `playback:heartbeat` | as above, no `forceSeek` | host only (ignored from others) | Same, with `isHeartbeat: true` |
| `queue:add` | `track` | host; guests unless approval is required | Appends; `room:queue`; a system chat line |
| `queue:addBatch` | `tracks`, `sourceName`, `replace` | as `queue:add`; `replace` needs control | Appends many, or replaces the queue. The new client appends (`replace: false`) when a member sends a whole list. |
| `queue:remove` | `trackId` | host, or whoever added it | `room:queue` |
| `recommend:add` | `track`, `note` (120 chars) | anyone | With approval on: adds a suggestion, or a vote if it is already suggested. With approval off: straight into the queue. |
| `recommend:vote` | `recommendId` | anyone | Toggles the sender's vote |
| `recommend:approve` | `recommendId` | host | Moves it to the queue |
| `recommend:reject` | `recommendId` | host, or its author | Removes it |
| `chat:send` | `text`, `mentions?` (member ids) | anyone | `chat:new` to everyone. `@Name` in the text is resolved to a mention by the server. |
| `room:settings` | any of `name`, `isPublic`, `allowGuestControl`, `requireApprovalForRequests` | host | `room:settings` to everyone |
| `host:transfer` | `targetUserId` | host | `room:members` with the new host |
| `room:close` | — | host | `room:closed` to everyone, then close `4004` |

A request that is not allowed is answered with `room:error { message }` (Vietnamese,
shown to the user as is) to the sender only.

**Server → client**

| Event | Data |
| --- | --- |
| `room:state` | The whole room, sent once on joining: the summary's settings and host fields, plus `playback { track, isPlaying, positionSec, updatedAt }`, `queue`, `history`, `recommendations`, `members`, `messages`, `serverNow` |
| `room:sync` | `playback`, `serverNow`, `senderId`, `forceSeek`, `isHeartbeat` |
| `room:queue` | `queue`: tracks with `addedBy { id, name, avatarUrl }`, `addedAt`, `note?` |
| `room:history` | `history`: `{ id, track, playedBy, playedAt }`, newest first |
| `room:recommendations` | `recommendations`: `{ id, track, note, by, votes: [userId], voteCount, createdAt }`, most votes first |
| `room:members` | `hostUserId`, `members`: `{ id, name, avatarUrl, joinedAt, isHost }`, host first |
| `room:settings` | `name`, `isPublic`, `allowGuestControl`, `requireApprovalForRequests` |
| `chat:new` | `{ id, type: "system" \| "user", user: { id, name, avatarUrl, isHost } \| null, text, mentions: [{ id, name }], createdAt }` |
| `room:closed` | `code`, `reason` |
| `room:error` | `message`, `fatal?` |
| `pong` | `serverNow` |

### How members stay in step

The room's position is a reading: `positionSec` was true at server time `updatedAt`.
A member estimates the server clock (`ping`/`pong`, taking the reply as the middle
of the round trip) and extrapolates: `positionSec + (serverNow − updatedAt)` while
playing. Whoever controls the room reports every change; the host also restates
its position every 10 s (`playback:heartbeat`). A member seeks when told to
(`forceSeek`) or when more than 1.5 s away from the room. Measured locally: a
follower lands within about 0.1–0.5 s of the host.

The server relays and records; it does not advance the queue or the clock. Only a
client moves the room to the next track (the new client: the host's).

### Known weaknesses (fix when rooms move to Rust)

- The access token travels in the socket's query string. The Rust front door
  logs request paths only, never the query, for that reason.
- Every dropped connection writes "left" and "joined" lines to the chat. The new
  client hides a leave that is followed by the same member's return within a minute.
- A rejoining host of an otherwise empty room gets no "joined" line.
- `avatar` is whatever address a member supplies. The new client only displays
  pictures under `/api/avatars/`.
