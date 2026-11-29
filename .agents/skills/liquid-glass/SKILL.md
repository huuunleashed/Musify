---
name: liquid-glass
description: Put Liquid Glass on a surface, tune its optics, debug it, or extend the engine in apps/web/src/glass. Use for anything involving refraction, frost, specular highlights or backdrop-filter.
---

# Liquid Glass

Real glass bends what is behind it. The engine computes, for each element, a
displacement map from Snell's law for that element's exact size and corner radius,
feeds it to an SVG filter used as `backdrop-filter`, and draws a specular rim for
the same shape.

## Using it

```tsx
import { Glass } from '@/glass';

<Glass as="nav" className="fixed top-4 rounded-full p-2">…</Glass>
<Glass as="button" variant="tinted" optics={{ bezel: 12, refraction: 16 }}>Phát</Glass>
```

- Shape comes from the element's own `border-radius`. Size comes from layout.
- `variant`: `regular` (chrome), `clear` (small controls over artwork), `tinted`
  (the one primary action), `sunken` (a well inside another glass surface).
- `optics`: `bezel` (rim width, px), `refraction` (peak displacement, px),
  `dispersion` (colour fringing, fraction), `specular`, `lightAngle`, `profile`,
  `ior`. Defaults are in `engine.ts`. Small elements want a smaller bezel.
- Outside React: `attachGlass(element, optics)` returns `{ update, destroy }`.
- Tune live on `/lab/glass` (see "The Lab" below).

## Where glass belongs

On the layer that floats above content: navigation, the player, toolbars, menus,
the primary action. Not on content cards, list rows or page sections — glass needs
something moving behind it, and a page of glass boxes is the look Musify
exists to avoid. Layout must let content scroll **under** the chrome.

The exception is a tile that is itself a control and has no artwork: the mood and
genre tiles (`tracks/GenreChips.tsx`). The owner asked for those in glass
(2026-11-29; flat washes with a colour stripe read as filler). Give such a tile
something to bend: a light in its own colour sits behind it (a sibling, never a
parent), off the label, and moves on hover. Keep their optics small
(bezel 16, refraction 28, no dispersion), since a page holds a dozen of them.

## Modes (`mode.ts`)

| Mode | When | Looks like |
| --- | --- | --- |
| `refract` | Blink (Chrome, Edge, Android WebView, Electron) | Lens + frost + rim |
| `frost` | Safari, Firefox, or lens switched off | Blur + tint + rim |
| `solid` | Transparency off (user setting, or OS preference when set to follow it) | Opaque + rim |

Only Blink renders SVG filters inside `backdrop-filter`; this is a browser limit.
Settings live in `localStorage["musify.glass"]` as
`{ "transparency": "system" | "on" | "off", "refraction": boolean, "clarity": 0–1 }`.

## Clarity

`clarity` is how see-through the glass is, and the listener sets it with a slider.
`mode.ts` writes it to the root element as `--lg-clarity`; `glass.css` derives
everything from that one number:

| | at 0 (dense) | at 1 (clear) |
| --- | --- | --- |
| Tint strength (`--lg-density`, between `--lg-dense` and `--lg-thin`) | 0.8 | 0.04 |
| Blur in refract mode (`--lg-frost`) | 14 px | 0.5 px |
| Blur without the lens (`--lg-frost-solo`) | 30 px | 1 px |
| Backdrop brightness, dark schemes | 1.1 | 0.8 |
| Backdrop brightness, light scheme | 1.0 | 1.14 |

- **100% means barely any blur.** The owner asked for exactly that; do not put a
  floor under the blur to "protect legibility".
- Legibility comes from the other two: the backdrop is dimmed (or, on light,
  lifted) as the glass clears, and surfaces that hold text keep more tint. Menus
  and panels use `variant="panel"`, whose `--lg-thin` is 0.5 instead of 0.04.
- A scheme changes the tint by setting `--lg-ink`, `--lg-dense` and `--lg-thin`,
  never `--lg-tint` directly, or the slider stops working for that scheme.
- Defaults are the owner's own (2026-11-28): clarity 0.95, transparency `on`
  (glass stays transparent even if the OS asks for less; "Theo hệ thống" is in
  Settings), lens on. Optics: bezel 27, refraction 50, dispersion 0.1, specular
  0.65, light angle 0 (`DEFAULT_OPTICS` in `engine.ts`).

## The Lab

`/lab/glass` is where the material is tuned, by the owner as much as by agents.

- Its optics sliders start a **trial** (`tuning.ts`, sessionStorage
  `musify.glass.trial`) that every glass surface in the app follows for the rest
  of the tab's session, the navigation and player included. A surface that asks
  for its own bezel or refraction (small controls do) is scaled in proportion,
  so nothing is left out of the preview.
- "Độ mờ" (frost) sets `--lg-frost-fixed` on the root, which every surface's
  `backdrop-filter` prefers over the clarity-derived blur. Until it is moved it
  shows the blur clarity gives (`clarityBlur`, which must match `glass.css`).
- Transparency, clarity and lens there are the listener's real settings.
- "Sao chép thông số" copies the values as JSON; when the owner settles on a
  look, it goes into `DEFAULT_OPTICS` / `DEFAULT_GLASS_SETTINGS`.
- A knob that does not visibly change anything is a bug: the first Lab passed a
  frost value down that every `.lg` then overrode with its own `--lg-frost`.

## Rules

1. **No `opacity`, `filter`, `mask` or `mix-blend-mode` on any ancestor of glass.**
   Those make the ancestor a backdrop root and the glass can no longer see the page.
   Animate glass with transforms. Fade siblings, not parents.
2. Glass inside glass only sees the outer surface. Use `sunken` there, or plain
   washes (`bg-wash`).
3. Keep glass surfaces few and small. Each is a backdrop re-render per frame while
   content moves under it; dispersion costs three displacement passes.
4. How glassy a surface looks is the listener's setting (see Clarity). Do not hard-code
   a tint alpha or a blur on a surface; use `panel` for menus that hold text and
   `clear` only where the content is an icon or a short label.
5. A radius change without a size change is not observed. Call `handle.update({})`.
6. **A glass element never scrolls itself.** Its rim light is a `::before` inside it,
   so it scrolls away with the content and the surface looks half lit (the charts'
   region switch on an iPhone, 2026-11-29). Keep the glass still and put the
   `overflow-*-auto` on a child (`min-w-0`/`min-h-0` so it can shrink).

## Files

| File | Role |
| --- | --- |
| `optics.ts` | Pure maths: bezel profile, rounded-rect field, displacement and specular pixels. Tested. |
| `filters.ts` | Reference-counted registry of SVG `<filter>` nodes. |
| `engine.ts` | `attachGlass`: measure, render, cache, set `--lg-filter` / `--lg-specular` / `data-lg-mode`. |
| `mode.ts` | Settings and mode resolution. Tested. |
| `glass.css` | The material. Variants override custom properties only. |
| `Glass.tsx` | React wrapper and `useLiquidGlass`. |

## Debugging

- Surface is opaque: mode is `solid`. Check the settings key above. The Claude
  preview pane reports "reduce transparency"; set transparency to `on` there.
- Surface is blurred but not bent: mode is `frost`, or the element is under a
  backdrop root (rule 1), or `--lg-filter` is unset — inspect `data-lg-mode`.
- Layout utilities ignored on a glass element: some CSS escaped `@layer components`.
- Distorted corners: the map was built for another size. It regenerates on resize,
  throttled; if it never catches up the ResizeObserver is not firing (display
  contents, or the element is not the one that resizes).

## Extending

Planned and not built: a WebGL lens for Safari/iOS over backdrops the app renders
itself (the player), pointer-following highlights, and merging/morphing between
neighbouring surfaces. Add maths to `optics.ts` with tests first; keep `engine.ts`
free of React.
