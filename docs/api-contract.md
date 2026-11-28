# Musify API contract

What the server exposes today: the Rust front door (`apps/server`) for the routes
marked **served by Rust**, Express (`backend/src`) behind it for the rest. A route
moved to Rust keeps its Express shape unless a difference is written down here. All HTTP routes live under `/api`;
errors are JSON `{ "error": string }` with a non-2xx status.

Status column: **verified** = shape observed against the running server and written
below; **inventory** = route exists, request/response shape still to be written down
from the source before it is ported.

## Cross-cutting behaviour

The same rules in both servers (`apps/server/src/cors.rs`, `rate_limit.rs`;
`backend/src/index.js`).

- CORS allow-list, credentials allowed: any `http`/`https` origin on `localhost` or
  `127.0.0.1`, `capacitor://localhost`, `ionic://localhost`, and the origins in
  `CORS_ORIGIN` (comma-separated). Nothing else.
- Routes answered by the Rust server add `x-musify-served-by: rust`; everything else
  is forwarded to Express unchanged, with the caller's address appended to
  `X-Forwarded-For`.
- Rate limit: 600 requests / 60 s per client on `/api`, excluding `OPTIONS`,
  `/api/stream*` and `/api/health`. Over the limit → `429` with `Retry-After`. The
  client is the connection's address unless proxies are trusted
  (`MUSIFY_TRUSTED_PROXIES` for Rust, `TRUST_PROXY` for Express, which also counts
  Rust); then it is read from that far back in `X-Forwarded-For`.
- The device cookie (`Path=/api; HttpOnly; Secure; SameSite=None; Partitioned`) works
  when the web app is on another site, as on GitHub Pages.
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

### `GET /stream/:id` and `GET /resolve/:id` (Rust)

`:id` must match `^[a-zA-Z0-9_-]{11}$`, otherwise `400 { "error": "Invalid video id." }`.

Query, both routes:

| Parameter | Values | Meaning |
| --- | --- | --- |
| `q` | `low`; anything else is best | Quality. Best is about 130 kbit/s, low 50–65 kbit/s. |
| `fmt` | `m4a` (`mp4`, `aac`); `webm` (`opus`, `auto`) | Container. Without it the `User-Agent` decides: iPhone, iPad and Safari get AAC in MP4, everything else whichever sounds best (usually Opus in WebM). |

Each (id, quality, container) is a separate file in the server's cache.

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
early). The client asks `/resolve/:id` why; see below. One such case is
deliberate: `Nguồn âm thanh đổi giữa chừng. Hãy phát lại bài này.` — the two
addresses the server joins turned out to be different files, so it stopped
rather than splice them; the next request fetches the track from one address.

**`GET /resolve/:id`** starts fetching the track if need be, and answers when the
source has been found:

```json
{ "ok": true, "cached": "disk" }
{ "ok": true, "cached": "progressive", "bytesReady": 655360 }
{ "ok": true, "cached": "warming", "ext": "webm" }
{ "ok": false, "error": "Bài này không phát được trên YouTube (đã gỡ, riêng tư hoặc bị giới hạn)." }
```

`disk`: complete. `progressive`: being fetched, playable now. `warming`: this
request started it; `ext` is `webm` or `m4a`. The last is `503`. A failure is
remembered for 20 s, so asking why right after a failed stream does not start
another attempt; after that, asking starts one.

The web player uses it two ways: to have the next track in the queue fetched
30 s before the current one ends, and after an audio error to get the reason. If the answer is `ok`, the stream broke off
mid-way and the player picks it up again where the listener was, once per
play-through.

M4A files from YouTube are fragmented MP4 whose header states a wrong duration on
Apple devices. The server zeroes the duration fields in the first 64 KB before
any of it is served (only for a fragmented file with a valid segment index), and
holds those bytes back until it has.

## Accounts and sessions (`routes/admin.js`, `routes/passwordReset.js`) — inventory

| Method | Path | Auth |
| --- | --- | --- |
| GET | `/admin/bootstrap-status` | public |
| POST | `/admin/bootstrap` | public (first run only) |
| POST | `/admin/login` | public |
| POST | `/auth/register-request` | public |
| POST | `/auth/login` | public |
| POST | `/auth/device-session` | session |
| POST | `/auth/restore` | device cookie |
| POST | `/auth/logout` | session |
| POST | `/auth/forgot-password` | public |
| POST | `/auth/reset-password` | public |
| POST | `/stats/play` | session |
| POST | `/activity/heartbeat` | user |
| GET | `/announcements/public` | public (verified, below) |
| GET | `/announcements/unread` | user (verified, below) |
| POST | `/announcements/:id/read` | user (verified, below) |
| GET | `/avatars/:userId`, `/avatars/:userId/meta` | public |
| PUT, DELETE | `/profile/avatar` | user |

### Profile pictures (Express, verified)

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/avatars/:userId/meta` | Always `200`: `{ "exists": bool, "avatarUrl": "/api/avatars/<id>" \| null }` |
| GET | `/avatars/:userId` | The image, `Cache-Control: public, max-age=300`; `404` when unset |
| PUT | `/profile/avatar` | Bearer. Body `{ "dataUrl": "data:image/webp;base64,…" }` → `{ "ok": true, "avatarUrl": "/api/avatars/<id>?v=<ms>" }` |
| DELETE | `/profile/avatar` | Bearer → `{ "ok": true }` |

- The data URL must be WebP, JPEG or PNG and at most 350 KB decoded
  (`400 { "error" }` otherwise). The server stores the bytes as given; the client
  crops and scales (256 × 256).
- User ids must match `^[a-zA-Z0-9_-]{4,80}$`. The admin account's id
  (`admin:<name>`) does not, so an admin gets `401` on upload. Fix when this moves
  to Rust.

### Play statistics (Express, verified)

`POST /stats/play` with a session token, body `{ "trackId": "…", "duration": <seconds>, "title"?, "artist"?, "thumbnail"? }`
→ `{ "ok": true }`; `401 { "error": "Unauthorized" }` without a valid token,
`400` without a `trackId`. The names are optional (control characters dropped,
200 characters each; a thumbnail only if it is `https://`) and are stored with the
row, so the server's summaries name songs instead of ids; rows from before
2026-11-28 have none. Each call appends one row to the server's play history
(kept to the latest 20,000), which the admin dashboard and Wrap-Up read. The web
app calls it once per counted play (30 s heard, or half of a short track).
`POST /activity/heartbeat` (presence for the admin) is not called by the web app.

### Announcements, as listeners get them (Express, verified)

| Method | Path | Answer |
| --- | --- | --- |
| GET | `/announcements/unread` | Bearer. `{ "announcements": [<notice>] }`: active, for everyone or for the caller, not yet read, newest first, at most 50. The built-in admin account always gets `[]`. |
| POST | `/announcements/:id/read` | Bearer. `{ "ok": true, "id" }`. Idempotent. |
| GET | `/announcements/public` | No auth. `{ "announcements": [{ id, title, message, level, createdAt }] }`: active notices for everyone, newest 15. |

`<notice>` is `{ id, title, message, level, targetUserId, isActive, createdBy, createdAt }`;
`level` is `info` | `update` | `warning` | `urgent`. Two conventions ride in the
title, because the level is fixed by a check constraint in the Supabase schema:

- **Maintenance**: `[[maintenance]]` (or `[[maintenance:lock]]`, from Aurora) anywhere in
  the title or message. The web app shows such a notice from the public feed as a
  banner to everyone, signed in or not, and strips the tag before showing text.
- **Wrap-Up**: titles the server writes as `Musify Wrap-Up · Tổng kết năm 2026 của …`
  (or `… · Hành trình âm nhạc của …` for all time). The web app links them to
  `/wrap-up?year=…`.

The web app asks for unread notices once a minute while visible and when it comes
back into view; the public feed every five minutes.

## Admin (`requireAdmin`, Express; verified)

Every route needs `Authorization: Bearer <token>` of an admin: the built-in admin
account, or any account whose role is `admin`. Missing token: `401`
"Yêu cầu đăng nhập quyền Admin."; a token that is not an admin's: `403`.
Errors are `{ "error" }` in Vietnamese; `404` for an unknown id.

| Method | Path | Body → answer |
| --- | --- | --- |
| GET | `/admin/dashboard` | → `{ mode: "local"\|"supabase", supabaseConfigured, supabaseHost, syncedAt, summary: { totalUsers, approvedUsers, pendingRequests, rejectedRequests, totalPlays, distinctSongs, totalHours }, perUserStats: [{ userId, email, fullName, avatarUrl, role, status, totalPlays, distinctSongs, totalHours, lastPlayedAt }] }`, most plays first |
| POST | `/admin/sync` | → `{ ok, syncedAt, mode, supabaseHost, backfilledProfiles, dashboard, users }` (rereads everything; with Supabase it also backfills profiles) |
| GET | `/admin/users` | → `{ users: [{ id, email, fullName, role, status, note, rejectReason, createdAt, lastSignInAt, avatarUrl, totalPlays, distinctSongs, totalHours, lastPlayedAt }] }`, newest first |
| POST | `/admin/users` | `{ email, fullName, password, role }` → `201 { user }`, approved at once. Password 6–128 characters (the web app asks for 8); `409` for a known e-mail |
| PATCH | `/admin/users/:id` | any of `{ email, fullName, role, status }` → `{ user }`. `status`: `approved` \| `pending` \| `rejected` \| `suspended` (a suspended account cannot sign in) |
| POST | `/admin/users/:id/password` | `{ password }` → `{ ok: true }` |
| DELETE | `/admin/users/:id` | → `{ ok: true }`. Locally the account's plays and read receipts go with it. `400` for the caller's own account |
| POST | `/admin/requests/:id/approve` | → `{ ok, user }` (also from `rejected`) |
| POST | `/admin/requests/:id/reject` | `{ reason }` (300 characters, shown to the person) → `{ ok, user }` |
| GET | `/admin/announcements` | → `{ storage: "local"\|"supabase", announcements: [<notice> + readCount, readUserIds] }` |
| POST | `/admin/announcements` | `{ title (160), message (2000), level, targetUserId: "all"\|<id> }` → `201 { announcement }` |
| PATCH | `/admin/announcements/:id` | any of `{ title, message, level, isActive }` → `{ announcement }` |
| DELETE | `/admin/announcements/:id` | → `{ ok: true }` |
| GET | `/admin/wrap-up/preview?year=2026\|all&userId=me\|<id>` | → `{ ok, report, availableUsers: [{ id, fullName, email, avatarUrl, totalPlays }] }`. `report` is built from the server's plays: `{ year, periodLabel, isEmpty, user, overview: { totalPlays, totalSeconds, totalMinutes, distinctSongs, distinctArtists, activeDays, longestStreakDays, firstListenAt, peakDay, peakMonth }, topTracks, topArtists, timeBuckets, hourCounts[24], monthCounts[12], persona }`. Credits are not split: "Đen, JustaTee" is one artist. Days are UTC |
| POST | `/admin/wrap-up/send` | `{ year, targetUserId: "all"\|<id> }` → `201 { ok, year, sentCount, results }`: one `update` notice per approved account, its text a summary of that account's plays |
| GET | `/admin/server-health` | → `{ status: "healthy"\|"warning"\|"critical", warnings[], collectedAt, host, cpu, memory, disks[], thermals, power, energySummary, network, process, history: [{ at, cpuPercent, ramPercent, … }] (30 points, 10 s apart), services: { adminDb, rooms } }`. Temperature and power only on Linux |
| PATCH | `/admin/server-health/power-config` | `{ pricePerKwhVnd, systemOverheadWatts }` → `{ ok, energySummary }` (not used by the web app) |
| GET | `/admin/diagnostics` | → `{ ok, adminDb, rooms: { totalRooms, publicRooms, totalListeners } }` |
| GET | `/admin/activity` | presence from heartbeats; not used (the web app sends none) |

### `GET /admin/audio` (Rust)

What the audio side is doing. Rust has no accounts yet, so it asks Express: the
caller's `Authorization` header is sent to `/api/admin/diagnostics` and anything
but a `200` is passed back as it came. No header: `401` from Rust. Express
unreachable: `502`.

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

## Listen Together

Served by Express (`routes/rooms.js`, `lib/roomManager.js`), reached through the
Rust front door: the HTTP routes are proxied and `/ws/rooms` is tunnelled. Client:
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

- The session token travels in the socket's query string. The Rust front door
  logs request paths only, never the query, for that reason.
- Every dropped connection writes "left" and "joined" lines to the chat. The new
  client hides a leave that is followed by the same member's return within a minute.
- A rejoining host of an otherwise empty room gets no "joined" line.
- `avatar` is whatever address a member supplies. The new client only displays
  pictures under `/api/avatars/`.
