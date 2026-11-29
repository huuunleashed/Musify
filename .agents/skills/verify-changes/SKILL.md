---
name: verify-changes
description: How to check that a change to Musify actually works — static checks, running the servers, browser verification at desktop and phone sizes, and performance. Use before reporting anything as done.
---

# Verify changes

"It typechecks" is not "it works". Report what was actually run and seen; name what
was not checked.

## 1. Static checks

```sh
npm run check          # repo root: web typecheck + lint + tests, Rust clippy + tests
npm run build          # production build of the web app
node apps/server/scripts/smoke.mjs   # end to end, with all three processes running (25 checks; audio needs YouTube reachable)
```

For the Rust server, in `apps/server`: `cargo fmt --check`, `cargo clippy -- -D warnings`,
`cargo test`.

The owner's rule is write first, fix in a batch: write the whole slice, run these
once, fix everything together.

## 2. Run it

| Service | Command | Port |
| --- | --- | --- |
| Web app | `npm run dev` | 3100 |
| Rust server | `npm run dev:server` | 4000 |
| Express server (rooms) | `npm run dev:legacy` | 4001 |

The web dev server proxies `/api` and `/ws`; the target port is
`MUSIFY_BACKEND_PORT` (default in `apps/web/vite.config.ts`). Tools with a preview
launcher can use `.claude/launch.json` entries as a reference for the commands.

Local login, if a screen needs it: `ADMIN_USERNAME` (default `admin`) and the password
in `apps/server/.env`. Do not print the password, and prefer the throwaway accounts from
`qa-accounts.mjs` over the admin account; never use real accounts. Set
`MUSIFY_MAIL=log` there to read password reset codes from the Rust server's log
instead of sending mail.

## 3. Look at it

For anything visible, open it in a browser and check:

- Desktop width and 375 px wide. No horizontal scroll at either.
- Loading, error and empty states, not only the happy path. Stop the API server to
  see the error state.
- The console: no new errors. A `503` from `/api/stream` means the Rust server
  has no stream source (`yt-dlp` not on `PATH` and `YTDLP_PATH` unset).
- Keyboard: Tab reaches every control, focus is visible, Enter/Space activate.
- **Click through every new interaction.** Typecheck, lint and unit tests all passed
  on a build whose track menu crashed the app on first click. Open each menu, submit
  each form, and confirm the app is still mounted afterwards.
- With a modal sheet open, Tab must stay inside it (the rest of the app is `inert`).
- Glass: content visibly bends at the rims when scrolled underneath. If surfaces are
  opaque, read the debugging section of the `liquid-glass` skill first.

### When the app pane does not draw

The desktop app's browser pane stops painting while its window is covered:
screenshots come back as an old frame and clicks time out, though scripts still
run. Do not trust what it shows then. Take screenshots with headless Chrome
instead: `puppeteer-core` installed in the scratchpad, `executablePath`
`C:/Program Files/Google/Chrome/Application/chrome.exe` (Edge exits at once here),
run from PowerShell (the Git Bash sandbox blocks the browser), a fresh
`--user-data-dir` per run, and the app's settings put in `localStorage` with
`evaluateOnNewDocument` before the page loads. It sees localhost and nothing of
the owner's own browser profile. Keep the profile directory's path short (say
`%TEMP%\m12345`): under the scratchpad's long path, Chrome cannot open
CacheStorage, and the service worker fails to install with an "Unexpected
internal error" that looks like an app bug.

### Anything with two people in it (rooms)

`node apps/server/scripts/room-peer.mjs` is a second member: it makes a throwaway
local account, joins or opens a room, and takes commands over `localhost:4599`
(`/state`, `/join`, `/create`, `/send`, `/leave`, `/quit` — the header of the file
has examples; `/quit` deletes the account). Drive it while watching the browser,
and test both directions: the browser leading and the browser following.

- Send Vietnamese text to it from a UTF-8 file (`curl --data-binary @file.json`).
  Typed into a Windows shell it arrives as mojibake and `@mentions` stop matching.
- To compare positions, read the dock's progress bar (`scaleX` × duration) against
  `positionSec + elapsed` from the command you sent.
- A second signed-in browser needs a second account: register one and approve it
  with the admin API from a script that reads `apps/server/.env` itself (as
  `qa-accounts.mjs` does). Do not read the admin password into the conversation.
- Editing a store module while the page is open makes Vite reload the page; a
  socket test in progress is cut. Finish edits, reload, then test.
- The console keeps old errors across reloads; check the time of an error before
  believing it belongs to what you just did.

### Offline

Stopping the API server is the quick check: saved tracks must keep playing and
everything else must say why it cannot. The real check needs the service worker,
so: `npm run build`, open port 4000 in a real browser (an isolated context keeps
it away from your own data), save a track, reload once so the worker controls the
page, switch the network off in DevTools, then load a page and play the track.
Under DevTools' offline emulation `navigator.onLine` stays `true`; do not treat
that as the app being wrong.

To prove a track played from the device, look at the page's resource entries
(`performance.getEntriesByType('resource')`): there must be no new
`/api/stream/<id>` request when it starts.

### Production build and PWA

`npm run build`, then open the Rust server's port (4000): it serves `apps/web/dist`.
That is the only way to exercise the service worker, which is off in development.
Embedded preview browsers may refuse to register service workers at all; check in
a real browser (worker `active`, a `workbox-precache` cache present). A second
browser is also where OS-level preferences such as reduced transparency are real.

## 4. Performance

- Scroll a long list under the glass and watch for dropped frames. A quick measure:
  record `requestAnimationFrame` deltas while scrolling programmatically; steady
  deltas at the display's frame time is the bar.
- Check the build output for bundle growth; lazy-load heavy routes.
- Glass and blur are the expensive parts. More than a few glass surfaces on screen
  is a design problem before it is a performance problem.
- Numbers from a fast laptop say little about phones. Say which device a number
  came from.

## 5. Report

State: what was run, what passed, what was seen in the browser, and what was not
verified and why. Then log it (`resume-and-log`).

## Signed-in pages (admin, notices, anything behind an account)

Never sign a browser in with the owner's admin account: its password lives in
`apps/server/.env` and does not belong in a conversation. Make throwaway accounts on
the local server instead:

```sh
node apps/server/scripts/qa-accounts.mjs create   # QA admin + QA listener
node apps/server/scripts/qa-accounts.mjs plays    # named plays for the listener
node apps/server/scripts/qa-accounts.mjs delete   # every @musify.test account, QA notices
```

The passwords are in `musify-qa-accounts.json` in the system temp folder. Delete
the accounts when done, and anything you put into the browser's storage for a
test (say, rows in the `musify-plays` IndexedDB); note what was there first.

Signing in syncs the library and settings. A test account signed in on a profile
that already has a library merges that library into the account (first sign-in
on a device) or replaces it (a different account than last time). Use a profile
or origin whose local data does not matter: `http://127.0.0.1:3100` has its own
storage, apart from `localhost:3100`.

Screenshots of glass taken right after something opens can catch it mid-way
(dialogs, popovers): wait a second and take another before calling it broken.

## The deployed build

The Pages build differs from the local one in two ways: every path sits under
`/Musify/` (`VITE_BASE`) and the API is on another site (`VITE_SERVER_ORIGIN`).
Check a change that touches paths, fetches, cookies or the router with

```sh
VITE_BASE=/Musify/ VITE_SERVER_ORIGIN=http://localhost:4000 npm run build
```

and read `apps/web/dist/index.html` and `manifest.webmanifest`: every URL must
start with `/Musify/`. New code that calls the server goes through `lib/server.ts`;
a bare `/api` path works locally and breaks only on Pages. After a deploy, check
the server's `/api/health` and open both the Pages site and the server's own
address (both are in `docs/DEPLOY.md`). Railway's logs: `railway logs --service musify`.

## Notes on the owner's machine (Windows)

- Rust is the `stable-x86_64-pc-windows-gnu` toolchain (no Visual Studio tools).
  Shells opened before it was installed need `~/.cargo/bin` on `PATH`.
- In Git Bash, an argument that starts with `/` is rewritten into a Windows path;
  prefix the command with `MSYS_NO_PATHCONV=1` (for `VITE_BASE=/Musify/` above too).
- Express files use CRLF line endings; scripts that edit them must keep that.
- The desktop app's browser pane reports `prefers-reduced-transparency: reduce`
  although Windows has transparency on. The glass default ignores the OS for that
  reason; if a surface is solid in the pane, check the transparency setting first.
- Express's dev script watches `src` only. The Rust server does not reload: stop
  and start `npm run dev:server` after a change. Sessions survive restarts (they
  are in the database).
- Audio is cached under the system temp folder, `musify-server/audio`.
