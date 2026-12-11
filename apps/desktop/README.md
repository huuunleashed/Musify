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

To keep a test run off the installed app's library, point `APPDATA` and `LOCALAPPDATA` at a
scratch folder. The session is not in those: Credential Manager keeps one device cookie per
server address for every copy of the app, so two test runs against the same local server
share it, and signing out (or in as someone else) in one signs the other out too.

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
| `src/account.rs`, `src/account/` | The account page: its forms, the account's picture, name, password and devices, the toasts its actions leave; the checks and formats (`model.rs`), "Thói quen nghe" (`listening.rs`), a picture made ready to send (`avatar.rs`). |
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

Measured on this machine (RTX 3050 Laptop GPU, a 2560×1440 display at 100 %), local server,
signed in, home page loaded, with `scripts/measure.ps1` and 5 s samples. Single runs of the
same exe vary by tens of MiB (the shipped build below read 196.3, 184.6, then 139–146 MiB within
an hour), so compare builds alternately, several runs each. The high readings have come on
the first launch after a pause, with the CPU still above 0 % at the sample: the page was not
yet at rest.

| | exe size | private memory at rest |
| --- | --- | --- |
| dist from `Musify-Setup-0.1.0.exe` (4a0c74e), installed, 45 s settle, two runs | 31,784,448 B (30.3 MiB) | 174.3 MiB (0.62 % CPU, first launch), then 135.5 MiB |
| installer (`Musify-Setup-0.1.0.exe`, 4a0c74e) | 12,932,369 B (12.3 MiB) | — |
| release, artwork cropped and decoded at the window's scale (2026-12-11), 45 s settle, three runs alternating with the next row | 38,792,192 B (37.0 MiB) | 133.9–135.1 MiB (0 % CPU) |
| dist from `Musify-Setup-0.1.0.exe` (16c4550), same runs | 31,625,728 B (30.2 MiB) | 139.4–144.7 MiB |
| installer (`Musify-Setup-0.1.0.exe`, 16c4550) | 12,880,538 B (12.3 MiB) | — |
| release (thin LTO), artwork fetched as it shows (5c8be36), 30 s settle | 38,359,552 B (36.6 MiB) | 149.5 MiB (peak 152.6 MiB at 4 s, 36 threads) |
| release, every shelf's artwork fetched at launch (before, 2026-12-10), 60 s settle | 38,352,384 B (36.6 MiB) | 257.8 MiB (peak ~350 MiB, 458 threads) |
| dist (fat LTO, what the installer ships), before | 31,429,632 B (30.0 MiB) | 261.5 MiB |
| installer (`Musify-Setup-0.1.0.exe`), before | 12,825,320 B (12.2 MiB) | — |

At rest: 0 % of one core (the window draws no frames), 24 threads, cold start to a window
80–220 ms once the exe is in the disk cache (up to ~1 s on the first launch of a new build).

Artwork (`src/art.rs`) is what moves these numbers. A page asks for every picture it might
show, which on the signed-in home page is about 460; fetching each on its own thread and
keeping 500 decoded pictures (a tile is 400 px square at 2×, 640 KB) took ~350 MiB at launch
and ~258 MiB at rest. Now a list picture is fetched only when its cover comes on screen
(Rune's `on_intersection`), six downloads run at a time, newest first, and decoded pictures
are kept within 96 MiB, oldest dropped first (one dropped while on screen comes back when it
next scrolls into view). Large covers (the player, the aurora, a page's hero) are fetched at
once.

Each picture is decoded on its download thread and kept as the centred square a cover shows
(every cover draws `SurfaceFit::Fill`), at the largest size its kind is drawn (a row's
thumbnail 72 pt, a mosaic quarter 152 pt, a card 240 pt, the player's cover 576 pt) times the
window's own scale, read from `Tx::scale` each frame. Moving the window to a sharper display
fetches what was decoded too small again. On a 100 % display a card holds 240 px square
(307 KB with mipmaps) where it held 400 px; a 16:9 video still no longer holds the 44 % its
square cover cuts away, and is sharper than before (240 px of its height, not 225 stretched).
On a 200 % display a card holds 480 px, larger than before and sharp at the widest cards.

What remains is mostly out of the app's hands: the D3D12/wgpu driver heaps (device,
swapchain, Rune's glyph and image atlases, retained allocator blocks).

While playing (debug build, before the artwork change, sampled 13–17 s into a window run):
340.7 MiB private and 6.6 % of one core; steady-state playing memory in a release build has
not been measured yet. `measure.ps1 -Play` presses play on the media session, and on a fresh
launch nothing is queued, so that sample stayed at rest (0 % CPU, same memory).

## Bumping Rune

Rune is pre-release. Every Rune line in `Cargo.toml`, the dependencies and the whole
`[patch.crates-io]` block, uses one URL and one `rev`. To move: read `Cargo.toml` at the new
rev, copy its patch list, change every `rev`, build, and check for `Patch … was not used`.
