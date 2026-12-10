# Musify for Windows

A native music client for Windows, built on [Rune](https://github.com/anomalyco/rune) (Rust,
GPU-drawn, no browser engine inside). It talks to the same Rust server as the web app and is
meant to look and behave like the web app (`apps/web`), adjusted only where a desktop window
asks for it, plus a few things only a desktop app can do.

## Run it

```powershell
npm run dev:server                               # the local Rust server, port 4000
cargo run --manifest-path apps/desktop/Cargo.toml
```

A debug build talks to `http://localhost:4000`, a release build to the Railway server;
`MUSIFY_SERVER` overrides both (`src/config.rs`). Listening needs an account by default:
`node apps/server/scripts/qa-accounts.mjs create` makes throwaway local ones. Signing in
keeps the device cookie in Windows Credential Manager (`Musify Desktop`, per server), so the
next launch signs in by itself.

First build: Rune and its forks compile once (a few minutes); after that only this crate does.
The toolchain is the repository's (`stable-x86_64-pc-windows-gnu`); Rune's GNU build needs
MinGW-w64's `dlltool` and `as` on `PATH` (WinLibs provides them here).

## Check it

```powershell
cargo test --manifest-path apps/desktop/Cargo.toml
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path apps/desktop/Cargo.toml --check
```

Debug builds carry Rune's headless tooling. Render the window without opening it, with the
real network (`--realtime` runs `on_ready`), and drive it with a script:

```powershell
apps/desktop/target/debug/musify.exe --realtime --snap out.png --at 6 --size 1280x820
apps/desktop/target/debug/musify.exe --realtime --script s.json --snap out.png --at 12
apps/desktop/target/debug/musify.exe --realtime --tree tree.json --at 6
apps/desktop/target/debug/musify.exe --window-script s.json     # a real window, real audio
```

A script is `{"events":[{"t":3.5,"type":"tap","key":"<element key>","hold":0.03},
{"t":4,"type":"type","text":"…"},{"t":5,"type":"key","name":"Enter"}]}`. Headless runs make
no sound and Rune's player time does not run there; play audio in a real window
(`--window-script`). `RUNE_VIDEO_LOG=1` prints the media player's phases. Debug builds print
`musify: player …` lines on every state change and every 3 s of playback.

## How it is built

| File | What it is |
| --- | --- |
| `src/main.rs` | The app: window, own titlebar, the glass compositor, hooks. |
| `src/app.rs` | `State` (one per window, Rune's model), `poll` (takes what workers finished, moves playback on), the actions views call. |
| `src/api.rs` | The server's HTTP API (`docs/api-contract.md`), blocking, on workers. Shapes as serde types. |
| `src/stream.rs` | Audio over HTTP `Range` for Rune's player, with the session as a Bearer header. |
| `src/player.rs` | The queue, the clip, moving through the queue, fetching ahead, its own clock; the web's queue edits, shuffle, repeat and volume curve. |
| `src/now_playing.rs` | The Now Playing sheet's state: open, panel, the lit lyric, a queue drag, the sleep timer, the backdrop painter. |
| `src/lyrics.rs` | Lyrics per track from `/lyrics`, the LRC parser, the line being sung. |
| `src/sleep.rs` | The sleep timer and its arithmetic (wheel, labels, clock). |
| `src/art.rs` | Artwork: fetched on workers, decoded at the size it is drawn. |
| `src/catalog.rs` | Search, artist, playlist, album and genre data: what is fetched and kept, recent searches, the actions those pages call (`open_artist`, `open_collection`, `open_genre`). |
| `src/aurora.rs` | The aurora field, drawn on the CPU into a small picture. |
| `src/glass.rs` | Liquid Glass: the web engine's optics as a shader, run at every glass slot. |
| `src/session.rs` | The device cookie in Credential Manager. |
| `src/os/smtc.rs` | System Media Transport Controls: the Windows media overlay and media keys, wired to the player (see "Windows integration and packaging" below). |
| `src/theme.rs` | Colours, type, springs, from the web app's tokens. |
| `src/ui.rs` | Shared pieces: icons, buttons, covers, track rows, the heart and "more" buttons. |
| `src/library/` | The library (favourites, history, playlists, play counts, the timed play log, list views) in the web's shapes, kept in `%APPDATA%\Musify`, and the listener's taste made from it (`taste.rs`). |
| `src/browse.rs` | Home, mix and charts data: the loads, the home page's parts made from the library, the mix page. |
| `src/sync.rs` | Keeps the library in step with the account (`/me/sync/library`), with the web's three-way merge. |
| `src/views/` | The shell (`mod.rs`), nav capsule, dock, pages, dialogs. One file per surface. |

Rune in one paragraph: a view is a plain function `fn(&State, &mut Cx) -> El` that builds an
element tree (`row()`, `col()`, `el()`, `text()`), keyed for identity; handlers
(`.on_press(|s: &mut State| …)`) change state between frames and the view runs again; springs
animate whatever changed. Slow work goes to `rune::Latest` (latest-wins, debounced) or
`rune::task::spawn`, and comes back through `poll`. A still window draws no frames. Read
Rune's `crates/rune/README.md`, `REACT.md` and `examples/` at the pinned revision for the API.

### Liquid Glass

The web app's glass engine (`apps/web/src/glass`), ported as it is so the two look the same:
the same squircle bezel and Snell profile (`refractionProfile`), the same rim distance and
normal (`sampleRoundedRect`), the same red/green/blue displacement split, the CSS filter
chain (`blur`, `saturate(1.65)`, `brightness`) in sRGB as browsers apply it, the tint, and the
specular rim (`buildSpecularPixels`), all at the owner's tuning (`DEFAULT_OPTICS`, clarity
0.95). On the web this is an SVG filter plus two layers; here it is one WGSL shader in
`src/glass.rs`, run at an effect slot that asks Rune for a copy of what is drawn behind it.
When the web engine changes, change `glass.rs` to match.

`views::glass_panel(mark, radius, Variant)` puts a glass slot behind a surface's content,
with the web glass's shadow kept outside the box; `glass_panel_with(…, Optics)` takes a
surface's own optics where the web passes `optics={{ bezel, refraction }}`.
`Variant::{Regular, Panel, Clear, Tinted, Sunken}` are the web's `data-lg-variant`s, with the
tint, blur, saturation and brightness `glass.css` gives each. Each
slot copies the frame, so keep glass to the chrome and a few surfaces at once (not every list
item), and give every surface on screen its own `mark`. `cargo test` parses and validates the
shader with naga, so a WGSL mistake fails there, not on screen.

### Playback

`stream::open` (on a worker) makes an `HttpRangeStream` over ureq; `player.rs` turns it into
a Rune audio clip (Media Foundation decodes, WASAPI plays). Two things learnt the hard way:
handing Media Foundation the URL directly never played the fragmented MP4 the server sends,
and Rune reports a Windows audio clip's position only when the file states its length, which
the server zeroes in YouTube's M4A headers. So the stream goes through Rune's range reader,
and `player.rs` keeps its own clock.

## Windows integration and packaging

`src/os/` holds what only a desktop app has. Nothing there changes how a page looks.

- **System media controls (SMTC)** (`src/os/smtc.rs`): the Windows media overlay and the
  media keys, bound to the main window (`ISystemMediaTransportControlsInterop::GetForWindow`
  from `App::on_window` in `main.rs`). It publishes the track's title, artist and artwork
  (the thumbnail at 512 px), the timeline (position bucketed to whole seconds; Windows
  extrapolates while playing) and the playback status, exactly as the web app's
  `navigator.mediaSession` handlers do (`apps/web/src/player/store.ts`): play only plays,
  pause only pauses, next/previous/seek go to the player. Button events come back through
  `AppHandle::update`; publishing happens in `app::poll` and only on change, so at rest it
  costs nothing. The controls exist only in a real window — headless renders never attach.
- **One instance**: `rune::single_instance("Musify.Desktop")` at startup. A second launch
  hands itself to the running process (which brings its window forward) and exits.
  Rune's own tooling flags (`--snap`, `--script`, `--window-script`, `--tree`, `--realtime`)
  bypass the claim: a scripted render is not a launch and must work while the app runs.
- **Icon and version information**: `assets/musify.ico` (256/128/64/48/32/16 px, generated
  from `apps/web/public/icon-512.png` by `scripts/generate-icon.py`) and `assets/musify.rc`
  are compiled by `build.rs` with MinGW `windres` and linked into the exe; `main.rs` points
  Rune at icon resource 1 (`set_app_icon_resource`), so title bar, taskbar, Alt+Tab and
  Explorer all show it with nothing decoded at launch. `windres` comes from the same WinLibs
  toolchain as `dlltool`/`as` (`WINDRES` overrides its path); without it the build warns and
  ships without the resources. There is deliberately no `RT_MANIFEST` in the `.rc`: the GNU
  toolchain links a default manifest and two would fight; Rune/winit sets PerMonitorV2 DPI
  awareness at startup. The version in the `.rc` (0.1.0.0) is static — bump it with the
  package version.

### Installer

```powershell
winget install --id JRSoftware.InnoSetup -e   # once
apps/desktop/scripts/package.ps1               # dist exe + installer
apps/desktop/scripts/package.ps1 -Version 0.2.0 -Profile release -SkipBuild
```

`installer/musify.iss` (Inno Setup 6) installs per user — no admin: `{localappdata}\Programs\Musify`,
a Start menu shortcut, an optional desktop shortcut (task, checked by default), an Apps &
features entry with uninstall, and it launches Musify after install (not on a silent install).
It closes a running Musify before replacing the exe, and the setup itself needs no network:
it only carries the exe (a release build already points at the live server; see `src/config.rs`).
Output: `installer/output/Musify-Setup-<version>.exe` (git-ignored).

### Size and memory

Measured on this machine (RTX 3050 Laptop GPU), local server, signed in, home page loaded,
`scripts/measure.ps1` (settles 60 s by default) and 5 s samples. Settling takes about a
minute now (see "startup burst" below); rows are settled figures unless they say otherwise.

| | exe size | private memory at rest (settled) |
| --- | --- | --- |
| release (thin LTO), pre-merge code, settle 6–8 s (2026-12-10) | 36,589,056 B (34.9 MiB) | 146.2–156.0 MiB |
| release (thin LTO, GPU blocks 256 KiB–1 MiB as shipped in `main.rs`), merged code, 60 s | 38,352,384 B (36.6 MiB) | 257.8 MiB |
| dist (fat LTO, what the installer ships), merged code, 85 s+ | 31,429,632 B (30.0 MiB) | 261.5 MiB |
| installer (`Musify-Setup-0.1.0.exe`) | 12,825,320 B (12.2 MiB), sha256 `D0977EBA9E4F2CF4AF9C66566D1067F3D560EF86A326554CE45915C9C28F000B` | — |

Working set settled: ~252 MiB (dist) / ~264 MiB (release). CPU at rest settled: ~0 % of one
core in 5 s windows (0–0.6 %; the window draws no frames). Threads settled: 19–20. Cold
start to a window: 139–310 ms across runs.

Startup burst: in the first seconds the signed-in home page starts ~458 concurrent artwork
fetches — one Rune task each (`src/art.rs`), and Rune's task pool starts a thread whenever a
job arrives and none is idle (excess threads retire after a linger). Observed peak at 5 s:
458 threads, ~350 MiB private, ~4,700 handles, with brief CPU spikes to ~20 % of one core;
it drains over ~45–85 s to the settled figures above. A short settle therefore measures the
burst tail, not rest — this is also why the pre-merge rows (far fewer home fetches,
52–65 threads at sample time) are not directly comparable.

While playing, measured on the debug build (release builds have no script tooling to start
playback with): 340.7 MiB private, 361.5 MiB working set, 241 threads, 6.6 % of one core,
sampled 13–17 s into a `--window-script` run against the local server (the startup burst was
still decaying; a 7–11 s sample read 403.3 MiB / 470 threads / 7 %). Steady-state playing
memory was not measured — window runs are kept under 20 s — but it is the settled at-rest
figure plus the in-process Media Foundation player threads. (Pre-merge, the same debug
measurement read 187.2 MiB.)

Before/after: this feature's own additions (SMTC attach, icon resources, single instance)
add no measurable memory, and the wgpu block sizing in `main.rs` is unchanged since the
146–156 MiB measurement (that row already includes it). The settled rise to ~258–262 MiB
and the startup burst arrived with the merged home/library code: the signed-in home now
wants artwork for every shelf item (the ~458 concurrent fetches above, below-the-fold items
included), decoded at 2× and kept to a bound of 500 (`src/art.rs`: a tile decodes at
400 px), so decoded CPU copies plus their GPU uploads are the bulk of the rise. The app-side
levers — bounding concurrent artwork fetches, wanting only near-viewport art, lowering the
keep bound — live in `art.rs` and the home views, merged feature code outside this feature's
files, and are left as a follow-up. The rest is out of the app's hands as before: the
D3D12/wgpu driver heaps (device, swapchain, Rune's glyph and image atlases, retained
allocator blocks). Once the burst drains the settled figure is flat at ~0 % CPU.

## Bumping Rune

Rune is pre-release. Every Rune line in `Cargo.toml`, the dependencies and the whole
`[patch.crates-io]` block, uses one URL and one `rev`. To move: read `Cargo.toml` at the new
rev, copy its patch list, change every `rev`, build, and check for `Patch … was not used`.
