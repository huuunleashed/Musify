---
name: design-language
description: Musify's visual and motion language — colour, type, layout, glass, animation. Use before making any design decision in the web app, and to judge whether a screen looks generic.
---

# Design language

The previous interface was rejected as generic: nested rounded boxes, a glow on
everything, promotional banners above the content, one accent colour applied
everywhere. Every decision here is a reaction to that. This document describes the
current direction; it is expected to evolve — change it when the design does.

## Principles

1. **Colour comes from light, not from paint.** The page is near-black. Colour
   enters through the aurora field behind everything and through album art. The
   field takes its palette from whatever is playing (`lib/palette.ts`), or from
   the accent when the listener pins one; a wallpaper can take its place. Do not
   add a decorative gradient to a component.
2. **Content first.** The first thing on any screen is music: artwork, titles,
   something to play. No welcome headline, no feature promotion, no install banner
   above the fold. Empty states say what to do next in one line.
3. **Chrome is glass, content is flat.** Navigation and the player float as glass.
   Lists, grids and sections sit directly on the page with no box around them.
   Separate with space and type, not borders and cards.
4. **One primary action per view.** It gets the tinted glass. Everything else is
   quiet.
5. **Nothing fake.** If it is not built, it is not shown.

## Colour (`design/tokens.css`, `design/aurora.css`)

- `canvas` background; `ink`, `ink-2`, `ink-3` for text (primary, secondary,
  tertiary); `wash`, `wash-strong` for hover and selected fills; `line` for the rare
  hairline; `accent` follows the artwork.
- Text never sits directly on raw artwork without glass or a scrim behind it.
- Status colours are separate from the accent and used only for status.

### Schemes and accents (`design/themes.css`, `design/theme.ts`)

- Six schemes — dark (default), light, OLED, paper, espresso, dusk — plus "follow
  the system". Each has a tone, dark or light (`data-tone`); glass and aurora
  rules key on the tone, so a new scheme needs only its tokens. A scheme only
  reassigns tokens; components never test which scheme is active.
- Token values are plain variables in `themes.css` (`--canvas`, `--ink`,
  `--accent`…), mapped into Tailwind inline. In custom CSS write `var(--ink)`,
  not `var(--color-ink)`: only the plain names follow a scheme set on an element
  below the root.
- To draw a piece of UI in a scheme other than the page's (a preview), put
  `data-theme`, `data-tone` and `data-accent` on its root (and `--accent-h` for
  a pinned hue). Selectors that depend on the scheme inside it must start at that
  root, never at an ancestor (`.mini-app[data-tone='light'] > …`), or a dark
  preview on a light page picks up light rules.
- Never write a literal colour for text or fills in a component. Use `ink`,
  `ink-2`, `ink-3`, `wash`, `wash-strong`, `accent`, `on-ink` (text on an ink
  fill), `on-accent` (text on an accent fill or tinted glass), `warn`, `danger`,
  `surface`. `text-black`/`text-white` break one scheme or the other.
- The accent is a hue. By default it is the artwork's; the listener can pin one of
  eight, and a pinned accent also lights the aurora (otherwise picking one changes
  too little to be seen: it was reported as broken). The Now Playing sheet keeps
  the artwork's colours (`--art-*`) either way. Each tone chooses the lightness,
  so the same hue reads on light and dark.
- A wallpaper sits under a scrim of the canvas colour. The cover is automatic
  (picture brightness against the scheme's tone) until the listener moves the
  slider; never store a fixed cover for them, or switching scheme makes text
  unreadable.
- Check every new screen in light as well as dark before calling it done.

## Type

- **Display:** Bricolage Grotesque, condensed (`font-display` utility), heavy,
  tight leading. Used large and sparingly: page titles, track titles in hero
  positions, rank numerals.
- **Interface:** Be Vietnam Pro, 400/500/600.
- Numbers that change or align use the `tabular` utility.
- Every face must cover Vietnamese. Check for a `vietnamese` subset before adding one.
- Lyrics may be set in a face the listener picks (`player/lyricFont.ts`): Lora,
  Nunito and Dancing Script besides the two above, each loaded only when used.
- Text filled with a gradient (`background-clip: text`) is painted only inside its
  box: give it inline padding, taken back with a negative margin, or tightly set
  glyphs are cut at the edge (the stacked clock's minutes were, 2026-11-29).
- Sentence case. No all-caps tracked-out labels, no monospace as decoration.

## Layout

The owner's standing instruction (2026-11-28): **content uses the screen**. On a
desktop nothing sits in a narrow left-aligned column with empty space beside it,
and text is never wrapped at a fixed width smaller than the room it has.

- A page runs the full width of the window inside the gutter (`--gutter`, set by
  breakpoint in `design/tokens.css`; use `px-(--gutter)`). `Page` has no max width.
- **No `max-w-*` on content** — paragraphs, empty states, sections, lists. What
  keeps a line or a row a comfortable length is more columns:
  - `track-grid` for lists of track rows, `card-grid` for cover cards,
    `panel-grid` for blocks of settings or details. They add columns as space
    allows (auto-fill), so they also behave inside a side-by-side layout.
  - Wide screens get two panes where a page has an obvious "what this is" and
    "what is in it": the identity (cover, portrait, title, actions) in a sticky
    left column sized in `rem`, the list beside it filling the rest. Charts,
    artist, playlist, rooms and account do this.
  - A form lives in a column of a grid, not under a width cap.
- `bleed` on a sideways scroller runs it to the window edge.
- A fixed width is fine for chrome (the nav capsule, the dock, a popover) and for
  a grid column; it is not fine as a cap on content.
- Check a new screen at 1920 px as well as 1280 and 375. Empty space to the right
  of the content at 1920 is a bug.
- Content fills the window and scrolls under the floating chrome. Reserve bottom
  padding for the dock and nav; never reserve a column or bar that blocks content.
- Desktop: nav capsule top-centre, player dock bottom-centre. Phone: nav capsule at
  the bottom within thumb reach, dock just above it.
- Artwork is square with a small radius (`rounded-art`), larger radius only at hero
  size. Always through `design/Artwork`.
- Spacing does the grouping. If you reach for a border, try more space first.

## Motion

- Purposeful: movement explains where something came from or went. The active
  indicator slides between items (shared layout animation); the dock rises from
  where it lives; rows rise in on load.
- Springs for things the user moves or triggers; short eased fades for content
  swaps. Typical spring: stiffness 320–420, damping 32–34.
- Animate `transform` and, for non-glass elements, `opacity`. Never animate layout
  properties, and never fade an ancestor of glass. A dialog holds a glass panel,
  so it moves in and only its backdrop fades (`design/Dialog.tsx`).
- An appearance change (scheme, wallpaper, a look, relax mode) opens as a circle
  from the control that made it (`design/reveal.ts`, View Transitions). Use it
  for changes to the whole page, not for small ones.
- Relax mode (`design/relax.ts`, widgets in `features/relax`) hides whatever
  carries `data-relax-hide`, and the dock. New chrome that is not the backdrop gets
  that attribute.
- Big glass over moving content is redrawn every frame. Keep one large lens on
  screen at a time (Conclude's front card; the cards beside it are flat), no
  dispersion on large surfaces, and never move a large glass surface with the
  pointer: the owner found a hover tilt on Conclude's card laggy (2026-11-29).
  Soft lights behind glass are gradients, not `filter: blur`.
- Sound made visible (relax mode's wave, orb) is a made shape whose size follows
  eased band levels, as Siri's is. The raw or filtered waveform jitters from frame to
  frame however it is smoothed; the owner found it jerky (2026-11-29). Judge
  smoothness by measuring frame-to-frame change, not from a screenshot. Visuals read
  `requestSpectrum()`, never an analyser of their own: on iPhone and iPad it hands
  out an imitation, because routing the player through Web Audio there stops the
  music in the background. A control that offers such a visual says so in its hint.
- On phones the page fades out under the status bar (`.top-fade`, owner's choice
  2026-11-29) instead of being smeared by iOS's own blur there. A new top-level
  screen that scrolls starts below it (`Page` does this).
- Everything respects `prefers-reduced-motion`.
- Ambient motion (the aurora) is slow enough to go unnoticed.

## Checklist for "does this look generic?"

- Is there a box inside a box? Remove one.
- Is there a glow, gradient or border that carries no information? Remove it.
- Is the accent colour used more than once in this view? Pick the one that matters.
- Is anything above the first piece of music? Move it or cut it.
- Would the screen still work with the artwork removed? If yes, the artwork is not
  doing enough.
