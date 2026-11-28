---
name: api-contract
description: Read, document or change an Musify server endpoint or WebSocket message. Use before calling an endpoint from the web app, before porting a route to Rust, and whenever server behaviour changes.
---

# API contract

`docs/api-contract.md` is the agreement between the web app and whichever server is
answering (Express today, Rust as routes move). Two servers and one client only
stay compatible if the contract is written down and kept true.

## Rules

- **Document before you depend.** An endpoint marked "inventory" has no written
  shape. Write its shape from the server source before calling it from the web app
  or porting it.
- **Verified means observed.** Mark a shape "verified" only after seeing a real
  response from a running server. Otherwise say it was read from source.
- **Change the contract and the code together.** A behaviour change without a
  contract change is a bug in the contract.
- **Rust matches Express first.** Port a route byte-compatible, switch traffic,
  delete the Express route. Improve the design afterwards, as a contract change.

## Documenting an endpoint

Read the route in `backend/src/routes/<file>.js` and the `lib/` functions it calls.
Record:

- Method, path, auth requirement (public, user, admin, device cookie).
- Query, path and body parameters with types, limits and defaults — copy the
  validation, including the exact bounds.
- Success response with a real example, and which fields can be null or absent.
- Every error status and its body.
- Caching (TTL, cache key, bypass flag), rate limiting, and headers that matter
  (`Range`, `Content-Type`, `Cache-Control`, cookies).
- Side effects (writes, outbound calls, background work).

Then add or update the typed client function in `apps/web/src/lib/api.ts`.

## Where things are on the server

| Concern | Files |
| --- | --- |
| Routing, CORS, rate limit, static files | `backend/src/index.js` |
| Search, artists | `routes/search.js`, `lib/youtube.js`, `lib/searchRanker.js` |
| Charts | `routes/charts.js`, `lib/charts.js` |
| Streaming | `routes/stream.js`, `lib/ytdlp.js`, `lib/fastResolver.js`, `lib/diskCache.js`, `lib/mp4Fix.js` |
| Lyrics | `routes/lyrics.js`, `lib/lyrics.js` |
| Recommendations | `routes/recommend.js`, `lib/recommend.js` |
| Accounts, admin | `routes/admin.js`, `lib/adminStore.js` |
| Listen Together | `routes/rooms.js`, `lib/roomManager.js` (WebSocket at `/ws/rooms`) |

## Checking a live response

```sh
curl -s "http://127.0.0.1:4000/api/charts?region=vn&limit=5"   # Rust front door
curl -s "http://127.0.0.1:4001/api/announcements/public"    # Express directly
```

Only against the local servers. Never probe a deployed server, ours or anyone else's,
to learn a shape: read the code and run it locally.
