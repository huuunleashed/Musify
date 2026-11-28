---
name: build-web-feature
description: Add or change a view or feature in the Musify web app (apps/web). Covers where code goes, how data and state are handled, and what a finished feature includes.
---

# Build a web feature

## Where things go (`apps/web/src`)

| Folder | Holds |
| --- | --- |
| `app/` | Root component, providers, route table. |
| `shell/` | Chrome that is always on screen: nav, backdrop, layout. |
| `features/<name>/` | One feature: its page, components, queries, local state. |
| `player/` | Playback state, queue rules, the audio element, player UI, shortcuts. |
| `library/` | Favourites, playlists, history (device-local store + pure model). |
| `tracks/` | Track row, track menu, shelves, artist chips — shared by every list. |
| `account/` | Who is signed in (token in memory, session restored from a cookie). |
| `rooms/` | Listen Together: wire format, sync maths, room state, the socket store. |
| `downloads/` | Offline copies: IndexedDB, the download queue, the iOS MP4 header fix. |
| `design/` | Tokens, shared visual components (`Artwork`), ambient colour. |
| `glass/` | The glass engine. Use it; change it via the `liquid-glass` skill. |
| `lib/` | Helpers with no UI: API client, palette maths, formatting. |

A feature imports from `design`, `glass`, `lib`, `player` (and the shared state
in `account`, `library`, `tracks`). For a modal use `design/Dialog`; for a menu or a
small panel anchored to a button, `design/Popover` (`wide` for reading). Features do not import
from each other; shared pieces move down into `design` or `lib`.

## Steps

1. **Contract first.** Find the endpoint in `docs/api-contract.md`. If its shape is
   not written down, write it down from the server source before you call it
   (`api-contract` skill). Add a typed function in `lib/api.ts`.
2. **Route.** Add it in `app/App.tsx`. Lazy-load anything heavy or rarely visited.
   Add a nav entry only when the destination works.
3. **Data.** Server data through TanStack Query (`useQuery` with an `AbortSignal`,
   `keepPreviousData` when switching between sibling views). Client state in a small
   zustand store scoped to the feature, or plain `useState`.
4. **States.** Every view handles loading (skeleton shaped like the content), error
   (what failed, a retry), and empty (what to do next). No bare spinners on a page.
5. **Logic out of components.** Anything that can be a pure function is one, in a
   plain module with a `*.test.ts` beside it.
6. **Design.** Follow `design-language`. Glass is for floating chrome and the one
   primary action, never for content cards.
7. **Mobile.** Build at 375 px and at desktop width from the start. Touch targets at
   least 44 px. Respect `env(safe-area-inset-*)`. Leave room under the content for
   the player dock and nav.
8. **Verify** with the `verify-changes` skill, then log it (`resume-and-log`).

## Rules that have already bitten

- Never put `opacity` (or `filter`, `mask`) on an ancestor of a glass surface, even
  for a transition. It cuts the glass off from what is behind it. Dim or fade
  siblings instead; move glass with transforms.
- Unlayered CSS beats Tailwind utilities. Component CSS goes in `@layer components`.
- `Date.now()` and other impure calls do not belong in render. Format from data.
- Long lists: `content-visibility: auto` with `contain-intrinsic-size` on rows, and
  cap entrance-animation stagger so row 100 does not wait two seconds.
- YouTube thumbnails are letterboxed; always render art through `design/Artwork`.
  It also sends no referrer: Google's image hosts begin refusing hot-linked artwork
  that names the page asking, after some volume. Anything else that loads artwork
  (palette extraction, a canvas, CSS backgrounds) must do the same; the page-level
  `<meta name="referrer" content="no-referrer">` covers what cannot set it.
- Text is Vietnamese. Any new font must ship a Vietnamese subset.
- Read everything you need from an event **before** calling `setState` with an
  updater. `event.currentTarget` is null by the time the updater runs; that bug
  blanked the whole app once and passed typecheck and lint.
- Never use `scrollIntoView` inside a sheet or panel: it scrolls every ancestor.
  Scroll the specific container (`scroller.scrollBy`).
- Wrap new areas in `design/ErrorBoundary` so a rendering bug stays local.
- A row of mutually exclusive buttons is a `role="group"` with `aria-pressed`.
  Only use tab roles if you implement the whole tab pattern.
- Long lists of clickable lines (lyrics) get `tabIndex={-1}`; give keyboards one
  control that does the job instead.
- Features do not import from each other. Shared track UI lives in `src/tracks`,
  the library in `src/library`, playback in `src/player`.
- Run `npm run format` before the check; `format:check` is part of it.
- A zustand selector must return the same reference when nothing changed.
  `state.live?.queue ?? []` makes a new array on every call and re-renders forever;
  use a module-level empty constant.
- Anything that outlives a render and must survive a reload (a room, a draft) is
  written to storage when the action **starts**, not when the server confirms it:
  a reload in between otherwise loses it.
- Fixed chrome hides the bottom of the page. A panel that must be usable without
  scrolling (a chat with its input) is sized from `100dvh` less the nav and the
  dock, and checked at the first paint, not only after scrolling.
- Two files whose names differ only in case (`avatar.ts`, `Avatar.tsx`) are one
  file on Windows and macOS. The typechecker says so; do not create the pair.
- A script that edits many files must not be half-applied. If one pattern fails,
  restore the files (`git checkout -- .` right after a commit) and run it again
  whole; commit before running such a script so there is something to restore.
- Never show `error.message` from a raw `fetch` or a status text: both are
  English and technical ("Failed to fetch", "Bad Gateway"). Go through `api()`,
  which turns them into something a listener can read.
- Do not write a long inline script into a shell heredoc to edit files; this
  environment's shell chokes on quotes inside it. Write the script to a file and
  run the file.
- The player is driven from outside only through `SessionLink` and `follow`
  (`player/store.ts`). Do not reach for the audio element or add time-based
  "ignore my own echo" flags; add a case to the link instead.
