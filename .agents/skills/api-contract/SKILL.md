---
name: api-contract
description: Read, document or change an Musify server endpoint or WebSocket message. Use before calling an endpoint from the web app, before porting a route to Rust, and whenever server behaviour changes.
---

# API contract

`docs/api-contract.md` is the agreement between the web app and whichever server is
answering: Rust for everything but Listen Together, which Express still serves.
Server and client only stay compatible if the contract is written down and kept
true.

## Rules

- **Document before you depend.** Write an endpoint's shape from the server source
  before calling it from the web app or porting it.
- **Verified means observed.** Mark a shape "verified" only after seeing a real
  response from a running server. Otherwise say it was read from source.
- **Change the contract and the code together.** A behaviour change without a
  contract change is a bug in the contract.
- **Rust matches Express first.** Port a route byte-compatible, switch traffic,
  delete the Express route. Improve the design afterwards, as a contract change.

## Documenting an endpoint

Read the handler (`apps/server/src/routes/<area>.rs`, or `backend/src/routes/rooms.js`)
and what it calls. Record:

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

In `apps/server/src` unless marked Express:

| Concern | Files |
| --- | --- |
| Routing, CORS, rate limits, security headers, static files | `main.rs`, `cors.rs`, `rate_limit.rs` |
| Search, artists | `routes/search.rs`, `search/`, `artist.rs` |
| Charts | `routes/charts.rs`, `charts.rs` |
| Streaming | `routes/stream.rs`, `stream/` |
| Lyrics | `routes/lyrics.rs`, `lyrics/` |
| Recommendations, import | `routes/recommend.rs`, `recommend.rs`, `routes/import.rs`, `import.rs` |
| Sign-in, sessions, registration, password reset | `routes/auth.rs`, `accounts/` |
| Your own account, sync, pictures, plays, notices | `routes/me.rs`, `accounts/store.rs` |
| Admin | `routes/admin.rs`, `accounts/conclude.rs`, `system.rs` |
| Listen Together | Express: `backend/src/routes/rooms.js`, `lib/roomManager.js` (WebSocket at `/ws/rooms`) |

## Checking a live response

```sh
curl -s "http://127.0.0.1:4000/api/charts?region=vn&limit=5"   # Rust front door
curl -s "http://127.0.0.1:4001/api/rooms"                       # Express directly
```

Only against the local servers. Never probe a deployed server, ours or anyone else's,
to learn a shape: read the code and run it locally.
