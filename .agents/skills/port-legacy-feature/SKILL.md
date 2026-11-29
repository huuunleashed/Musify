---
name: port-legacy-feature
description: Carry behaviour over from Aurora (the app Musify was rewritten from) or from the Express server into the new code, then delete what it replaces. Use for any feature on the "Missing compared with Aurora" list, and for moving an Express area to Rust.
---

# Port a legacy feature

Two sources of old behaviour:

- **Aurora**, the app Musify was rewritten from. Its code is no longer in this
  repository. Read it at `github.com/Izzy1504/aurora-music` (clone it outside this
  repository), or, on the owner's machine, from the local branch that holds the
  pre-release history: `git show archive/aurora-history~N:frontend/src/...`. The
  "Missing compared with Aurora" list in `docs/STATUS.md` says what is left.
- **Express** (`backend/`), which still serves Listen Together rooms. Moving them
  to Rust is a port too; see `rust-server` for the server side of it. The account,
  admin and health code it had is in git history (deleted on 2026-11-29).

Old code is not kept running beside the new: it is read, ported, and deleted.

## Steps

1. **Read the old feature end to end.** In Aurora: the component, the stores it
   touches (`frontend/src/store`), helpers (`frontend/src/lib`), API calls
   (`frontend/src/api`), and the server route behind them. Old files are large and
   mix concerns; list what the feature does for the user before designing.
2. **Separate behaviour from implementation.** Port what it does, not how it is
   written. Old structure (2,000-line components, one global stylesheet, view state
   in a store instead of a router) is not carried over.
3. **Keep the hard-won fixes.** Some old code encodes real device bugs. Carry the
   logic and its reason across, with a test where possible. Known ones still to
   port: Aurora's `frontend/src/hooks/useAudioEngine.js` and `useMediaSession.js`
   (background playback and lock-screen controls on Android and iOS). Already
   ported, for reference: the iOS fMP4 header fix (`apps/server/src/stream/mp4.rs`,
   `apps/web/src/downloads/mp4.ts`), service worker updates that never interrupt
   playback or a room (`apps/web/src/app/pwa.ts`), Range handling and uncompressed
   audio (`apps/server/src/stream`). Check the git log of an old file for "fix:"
   commits before deciding something is unnecessary.
4. **Build it** with `build-web-feature` (or `rust-server` for server routes).
5. **Record the gaps.** Anything the old feature did that the new one does not goes
   into "Missing compared with Aurora" in `docs/STATUS.md`, with enough detail to
   rebuild it. Take the item off the list when it is done.
6. **Delete what it replaces** in the same change: an Express route and its helpers
   once Rust serves it, a temporary shim once nothing needs it.
7. **Verify and log.**

## Worked example: Listen Together

Aurora's room store (1,200 lines) synchronised players by watching the audio element
and suppressing its own echoes with timers. The port kept the wire protocol and the
numbers that were tuned in use (1.5 s drift tolerance, 10 s heartbeat, the reconnect
back-off) and replaced the mechanism: pure modules for the protocol, the arithmetic
and the state, and an explicit link between player and room. Where the old behaviour
was a side effect of that mechanism (a guest's local changes being undone ten
seconds later), the port chose a rule and wrote it down in `docs/STATUS.md` instead
of reproducing the accident.

## Do not

- Do not copy old JSX and convert it line by line. That imports the problems.
- Do not point a local build at Aurora's deployment or anyone else's service to "see
  how it behaves". Use the local servers, or read the code.
- Do not push anything to Aurora's repository.
