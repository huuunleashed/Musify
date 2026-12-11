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
no sound: Rune gives them a silent audio output whose clock runs, so the bar moves there too;
hear it in a real window (`--window-script`). Debug builds print `musify: player …` lines on
every state change and every 3 s of playback, and `musify: audio …` for the output's events.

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
| `src/stream.rs` | Audio over HTTP `Range`, with the session as a Bearer header. |
| `src/audio/` | Playback's audio path: the M4A's fragments (`mp4.rs`), AAC decoding (`aac.rs`), the decoded music waiting for the device (`ring.rs`), the equalizer's filters and the volume (`filter.rs`), and the track playing through Rune's `AudioOutput` (`engine.rs`). See "Playback" below. |
| `src/player.rs` | The queue, the current track's engine, moving through the queue, fetching ahead; the web's queue edits, shuffle, repeat and volume curve. |
| `src/equalizer.rs` | The equalizer as numbers (bands, presets, RBJ coefficients, the response curve, the preamp that keeps it from clipping) and its settings, kept in `%APPDATA%\Musify\equalizer.json`. |
| `src/now_playing.rs` | The Now Playing sheet's state: open, panel, the lit lyric, a queue drag, the sleep timer, the backdrop painter. |
| `src/lyrics.rs` | Lyrics per track from `/lyrics`, the LRC parser, the line being sung. |
| `src/sleep.rs` | The sleep timer and its arithmetic (wheel, labels, clock). |
| `src/art.rs` | Artwork: fetched on workers, decoded at the size it is drawn. |
| `src/catalog.rs` | Search, artist, playlist, album and genre data: what is fetched and kept, recent searches, the actions those pages call (`open_artist`, `open_collection`, `open_genre`). |
| `src/aurora.rs` | The aurora field, drawn on the CPU into a small picture: the scheme's strength, still, breathing or flowing. |
| `src/glass.rs` | Liquid Glass: the web engine's optics as a shader, run at every glass slot, in the listener's clarity, tier (lens, frost, solid) and scheme. |
| `src/settings.rs`, `src/settings/` | What the listener chose for the look and the feel, in `%APPDATA%\Musify\settings.json`: `scheme.rs` (schemes, tones, accents, the tokens of each), `glass.rs`, `motion.rs`, `wallpaper.rs` (the shipped pictures, the cover, getting a picture ready), `looks.rs`, `lyric_font.rs`, `player_prefs.rs` (volume, mute, shuffle, repeat: `player.json`), `sync.rs` (the settings document and its three-way merge). Pure and tested. |
| `src/appearance.rs` | Makes the look from the choices, the system and the artwork: resolves the scheme, remakes `s.theme`, lights the aurora (artwork or pinned accent), hands the glass its look, follows the wallpaper. Runs from `app::poll`. |
| `src/backdrop.rs` | The wallpaper at work: its picture made ready for the window on a worker, the listener's own picture added (`wallpaper.jpg`) and removed, the small pictures the settings page previews with. |
| `src/session.rs` | The device cookie in Credential Manager. |
| `src/os/smtc.rs` | System Media Transport Controls: the Windows media overlay and media keys, wired to the player (see "Windows integration and packaging" below). |
| `src/theme.rs` | The tokens a view reads (the scheme's are made in `settings/scheme.rs`), type, springs, the fonts the app carries. |
| `src/ui.rs` | Shared pieces: icons, buttons, covers, track rows, the heart and "more" buttons. |
| `src/library/` | The library (favourites, history, playlists, play counts, the timed play log, list views) in the web's shapes, kept in `%APPDATA%\Musify`, and the listener's taste made from it (`taste.rs`). `transfer.rs` is "Xuất thư viện" and "Nhập thư viện": the web's export file and its merge, and the Save and Open dialogs. |
| `src/downloads.rs`, `src/downloads/` | Tracks kept on this computer for listening offline: the queue (two at a time) and its workers (`downloads.rs`), the pure rules and the web's row format (`model.rs`), one download on a worker (`fetch.rs`), the folder and its index (`disk.rs`), and `Local`, the handle the player, the lyrics panel and the library ask whether a track is kept (`local.rs`). See "Downloads" below. |
| `src/importing.rs`, `src/importing/` | "Nhập playlist": the panel's state and workers (`importing.rs`), the list parsers, the matching rules and the search loop, with the web's tests (`model.rs`), and `POST /import/resolve` (`api.rs`). |
| `src/browse.rs` | Home, mix and charts data: the loads, the home page's parts made from the library, the mix page. |
| `src/sync.rs` | Keeps the library and the settings in step with the account (`/me/sync/library`, `/me/sync/settings`), with the web's three-way merge. |
| `src/account.rs`, `src/account/` | The account page: its forms, the account's picture, name, password and devices, the toasts its actions leave; the checks and formats (`model.rs`), "Thói quen nghe" (`listening.rs`), a picture made ready to send (`avatar.rs`). |
| `src/admin.rs`, `src/admin/` | Quản trị, for admin accounts: what the page has fetched (`Query`, kept five minutes and asked again after a change, as TanStack Query does on the web) and typed, what its forms do, the inbox its workers answer through; the answers read and the figures formatted (`model.rs`), the admin endpoints (`api.rs`). |
| `src/conclude.rs`, `src/conclude/` | Musify Conclude: the page's state (`conclude.rs`: which period, where the plays come from, the card in front, the poster to save or copy), the report made from plays (`report.rs`, with the persona), the server's plays and the admin preview's summary (`data.rs`), the periods (`periods.rs`), the motion as functions of time (`motion.rs`), the poster's layout and PNG (`poster.rs`). |
| `src/notices.rs` | Announcements: the unread ones for the signed-in account (asked for once a minute while the window is in front and when it comes back), the maintenance notice for everyone (every five minutes), what was read, put off or hidden. |
| `src/rooms.rs`, `src/rooms/` | Nghe chung, Listen Together: the room this listener is in and what keeps the player in step with it (`rooms.rs`: the connection and its reconnecting, the timers, who leads whom, what the page's forms do, the lobby and the invite), the wire format and everything read from the socket before it is trusted (`protocol.rs`), the room's state and how each event changes it (`state.rs`), the sync arithmetic (`sync.rs`), the chat's "@" (`mentions.rs`), which member pictures are shown (`avatar.rs`), the HTTP routes (`api.rs`) and the socket's worker thread (`socket.rs`). See "Listen Together" below. |
| `src/player/shared.rs` | A room's hold on the player: what the room tells it (`Hold`), what it asks before acting (`Action`) and what it leaves for the room to read (`Note`). |
| `src/views/` | The shell (`mod.rs`), nav capsule, dock, pages, dialogs. One file per surface. |
| `src/views/rooms/` | Nghe chung's pages, a file per web file: the lobby (`lobby.rs`), an invite and the page's frame (`mod.rs`), the room (`room.rs`), its chat (`chat.rs`), its search for tracks to send (`add_tracks.rs`), the shared queue and the ways to send music to a room (`queue.rs`), small pieces and icons (`ui.rs`). |
| `src/views/conclude/` | Conclude's deck (`mod.rs`: the lights, the cards, the arrows, the dots), its pages (`slides.rs`), the choice of month or year (`picker.rs`) and the poster as an element tree that Rune reads back (`poster.rs`). |
| `src/views/notices/`, `src/views/lucide.rs` | The bell, the list under it, the dialog, the page and the maintenance banner; the few Lucide icons these two use that the other pages' icon sets lack. |
| `src/views/downloads.rs`, `src/views/import.rs` | The "Đã tải" tab (the downloads on their way, the summary, "Xóa tất cả"), "Tải tất cả" on a list and the track menu's download entry; and the "Nhập playlist" panel with its phases. |
| `src/os/disk.rs` | How much room the disk has (`GetDiskFreeSpaceExW`), for the "Đã tải" tab's "máy còn cho phép". |
| `src/views/admin/` | The admin page, a file per web file: the frame and tabs (`mod.rs`), the sections (`overview.rs`, `requests.rs`, `users.rs`, `notices.rs`, `conclude.rs`, `server.rs`), the dialogs (`dialogs.rs`), the lists that drop down (`select.rs`), small pieces and icons (`ui.rs`). |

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

The look glass is drawn in is the listener's (`glass::Look`, handed over by
`appearance::poll`): the clarity slider (`--lg-clarity`: tint, blur and the backdrop's
brightness all follow it, `Variant::material`), the tier (lens, frost without the lens,
or opaque with transparency off) and the scheme (a light scheme has white ink, a lifted
backdrop and lighter shadows, paper and OLED their own; `glass.css` and `themes.css` side by
side in `material`). Blurs wider than 3 px take a 5 x 5 grid of taps instead of the 3 x 3 a
small one does, and no colour split.

### Appearance

The scheme, accent, aurora strength, wallpaper, motion, glass and lyric typeface are the
listener's (`settings`, kept in `settings.json`, synced as the web's `settings` document).
`appearance::poll` turns them into the page: `s.theme` is made again from the scheme's tokens
(`settings::scheme::theme_for`) whenever a choice, the OS's light or dark, or the artwork's
hue changes, so a view reads `s.theme` and never asks which scheme is on (a view that must
differ between a dark and a light page asks `t.tone`). The OS's preferences reach `poll`
through `Appearance::see`, which the view calls each frame (`Cx` knows them, `poll` does not).
The aurora's lights are the artwork's, or a pinned accent's (`Accent::palette`), and the accent
takes their hue at the lightness the tone reads on. A wallpaper (`backdrop.rs`) is covered to
the window's shape and blurred on a worker, shown over the canvas under a scrim, and drifts as
a repeating `Sequence`.

### Playback

The client decodes the music itself, so it can go through the equalizer (`src/audio/`):

- `stream::open` (on a worker) makes Rune's `HttpRangeStream` over ureq: HTTP `Range` requests
  with the session as a Bearer header, 64 KiB chunks read four ahead, the whole track kept in
  memory (12 MiB cap) for seeking back. The local server is reached over IPv4: it listens on
  IPv4 only, and Windows takes two seconds to give up on `localhost`'s first address, `::1`,
  which made every track start two seconds late in development (the API's client still pays
  it once per connection).
- `audio::mp4` reads the server's `?fmt=m4a` file, YouTube's DASH audio: a fragmented MP4 whose
  header (`ftyp`, `moov`, `sidx`) is about a kilobyte, then a `moof` + `mdat` per ten seconds.
  Playback starts once the first fragment is in. A seek goes straight to the fragment the `sidx`
  names, by byte range; without a `sidx` it reads fragment headers on from the nearest one read.
  The server zeroes the lengths in the header; the `sidx` gives the exact length, which the bar
  uses (the catalogue's until it is read).
- `audio::aac` decodes AAC-LC with `symphonia-codec-aac` (pure Rust, stereo out).
- `audio::ring` holds about six seconds of decoded music ahead of the device, numbered by frame.
  While it is full, the decoder thread fetches up to 1 MiB of the file ahead.
- `audio::engine` plays it through Rune's `AudioOutput` in pull mode (WASAPI, 50 ms device
  buffer): the device's render callback takes frames from the ring at its own frame index and
  runs them through `audio::filter` (the equalizer's biquads, the preamp, volume and mute, every
  change gliding over 20 ms) on the way. The bar's time is the frame a seek landed on plus the
  frames Rune says were heard (`AudioPosition::heard_frames`, latency-adjusted), so it holds while
  bytes are late and stops when the music stops.

A track kept on this computer plays from its file in place of the server (`audio::local`: the
same demuxer reading bytes at an offset from the disk; the engine's `Input::File`). A seek costs one
read, nothing is fetched or prefetched, and the track needs no connection and no account.

Rune's media `Player`, used before 2026-12-11, decoded with Media Foundation and played inside
Rune: no sample could be reached for an equalizer, and its position needed the file's length,
which the server zeroes (the app kept its own clock). Two other ways were weighed: Media
Foundation's source reader through the `windows` crate (system decoders, HE-AAC too, nothing
added to the exe, but a COM byte stream to write and MF's own reading of these files to trust
for start-up and seeking), and symphonia's own MP4 reader (it scans every box of a seekable
file before the first frame, which over HTTP means the whole file, and does not use the `sidx`
to seek).

### Downloads

`apps/web/src/downloads/` ported (not `mp4.ts`, an iOS fix). A download is the whole file from
`/api/stream/:id?fmt=m4a&ahead=1` with the session as a Bearer header (`fmt=m4a` because the
player reads AAC in MP4 and the server picks the container by user agent otherwise), written to
`<id>.<attempt>.part` in `%LOCALAPPDATA%\Musify\downloads`, checked (the demuxer must open it and
the decoder must take its config) and renamed to `<id>.m4a`; the lyrics are fetched beside it.
`index.json` lists the tracks in the web's row shape (`id`, `track`, `size`, `mime`, `savedAt`,
`lyrics`). At launch `disk::load` drops rows whose file is missing or of another size, deletes
`.part` files, and deletes audio no row lists, but only when the index itself was read: an index
that cannot be read never costs the listener their music. Two downloads run at once, the rest
wait; cancelling frees the slot at once and the worker winds down on its own (its attempt number
keeps its file apart from a new download of the same track). Everything that asks whether a track
is kept holds a clone of `downloads::Local`, so the player (play it from disk, no sign-in, no
look-ahead request), the lyrics panel (the saved lyrics, no request) and the library (the "Đã
tải" list, the "Đã tải về" filter) never reach into the queue.

### Listen Together

Nghe chung is the web's rooms (`apps/web/src/rooms/`, `features/rooms/`) in this client; the wire
format is `docs/api-contract.md`'s "Listen Together".

- **The socket** (`rooms/socket.rs`) is one worker thread per connection: `tungstenite` for the
  framing and handshake, `rustls` with the roots `ureq` uses for `wss://` (so a local `ws://`
  and the live `wss://` are the same code), the session as a `Bearer` header (the web has to put
  the token in the address). It waits on the socket for 40 ms, then sends what the window
  queued. What it reads goes into an inbox that `rooms::poll` takes at the start of a frame;
  an event from a connection that has been replaced is dropped. Reconnecting (1.5 s growing to
  10 s, six tries), the 25 s ping that measures the server's clock and the host's 10 s heartbeat
  are `rooms.rs`'s timers, as `store.ts`'s are.
- **The player** knows nothing of rooms but a `Hold` the room hands it (`player/shared.rs`): who
  leads, who is the host, whether the room is playing, the head of its queue. Before it acts on
  the listener's behalf it asks (`Link::intercept`: a follower's play, skip and seek are
  refused, pressing play on a paused player while the room plays means "back to the room"), and
  after it acts it writes a `Note` (a track started, played or paused, moved, first heard) that
  `rooms::poll` reads and reports if this listener leads. The room drives the player with
  `Playback::follow`, which is never written down. The end of a track is the host's to act on:
  a follower waits for the room.
- **Staying in step** is `rooms/sync.rs`: the room's position is a reading (`position_sec` at
  server time `updated_at`), every member extrapolates it with their own estimate of the
  server's clock, and a follower is pulled back when more than 1.5 s away or when the room says
  so (`force_seek`). Two things beyond the web: the player here opens a track at a position it
  is given and does not ask again once the audio has loaded, so a track the room asked for is
  checked once when it is first heard (0.4 s), and a follower is looked at every 2 s in case the
  music stalled between the room's own messages.
- **Debugging**: debug builds print `musify: room …` lines (the socket opening and closing, the
  room joined, every step a follower takes with where the room and this player were, every
  report a leader makes). `musify: player …` lines say what the audio did.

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

While playing (release builds, 2026-12-11, a chart card pressed through UI Automation, the
Now Playing sheet closed again, sampled 12 s after the press, three runs each, alternating):

| | exe size | private memory playing | threads |
| --- | --- | --- | --- |
| the client decoding the music itself (this build), equalizer off | 39,586,304 B (37.8 MiB) | 155.5–161.9 MiB | 34–38 |
| the same, equalizer on (Rock) | same | 157.8–163.5 MiB | 34–36 |
| Rune's media player (5816a5e, before) | 38,807,552 B (37.0 MiB) | 159.0–162.4 MiB | 39–41 |

CPU read 4.7–14.3 % of one core across all nine runs, too noisy to tell them apart; the
equalizer's arithmetic is about 4.4 million multiply-adds a second (ten biquads, two
channels, 44.1 kHz). The decoder and the equalizer added 0.74 MiB to the exe. From the press
to the first sound on a track the server has cached: about 0.1 s (stream 2 ms, header 5 ms,
the device 51 ms, from the debug log), where both builds took about 2.2 s before the IPv4 fix
above. `measure.ps1 -Play` presses play on the media session, and on a fresh launch nothing
is queued, so that sample stays at rest.

Listen Together (2026-12-11): the release exe (thin LTO) is 45,446,144 B (43.3 MiB), 1,590,272 B
(1.52 MiB) more than the same build of `bbe8c54` before it (43,855,872 B). That is the rooms' own
code and `tungstenite` with the crates it needs (`rand`, `sha1`, `data-encoding`; the split was
not measured). Memory at rest was not measured again.

Settings and appearance (2026-12-11): the release exe is 42,679,296 B (40.7 MiB), 3.1 MB more
than the 39,586,304 B above. The embedded files are 0.37 MB of fonts (Lora, Nunito, Dancing
Script, subset to Latin and Vietnamese like the others) and 0.74 MB of wallpapers (four
pictures and their small versions, as WebP); the rest is code (the settings, the schemes'
tokens, the page and its controls, the JPEG encoder for the listener's own picture). Memory
at rest was not measured again.

## Bumping Rune

Rune is pre-release. Every Rune line in `Cargo.toml`, the dependencies and the whole
`[patch.crates-io]` block, uses one URL and one `rev`. To move: read `Cargo.toml` at the new
rev, copy its patch list, change every `rev`, build, and check for `Patch … was not used`.
