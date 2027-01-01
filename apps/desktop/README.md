# Musify for Windows

A native music client for Windows, built on [Rune](https://github.com/anomalyco/rune) (Rust,
GPU-drawn, no browser engine inside). It talks to the same Rust server as the web app and is
meant to look and behave like the web app (`apps/web`), adjusted only where a desktop window
asks for it, plus a few things only a desktop app can do.

## Playback on Windows

Saved files play first. With the production server selected, Musify next runs
the bundled `yt-dlp.exe` beside the app. Setup includes the standalone x64
helper with Python inside. The AAC lookup uses no external JavaScript runtime,
plugins, browser cookies or user config. It tries visionOS first, then android_vr
and visionOS together if lookup or opening fails. Each lookup has ten seconds.
The player prefers format 140 and accepts other direct HTTPS AAC-LC audio in M4A.
When audio alone is unavailable or fails to open, it can read the AAC track
inside a 360p MP4 (format 18). This costs more bandwidth.
Only Musify receives the app's session token. On an interruption the player
requests a fresh address and seeks back to the buffered position. It reserves
the last of three recoveries for the server. Missing helpers and exhausted
local attempts also fall back to the server. The playback log records failed
stages and elapsed times without signed addresses or helper output.
Downloads, queue prefetch and loudness still use the server.
Local development servers skip the helper.

To test recovery without network access, generate a long AAC fixture and
run the muted Windows test from this directory in PowerShell. It fails the
first lookup, cancels the active stream and seeks beyond the read-ahead.

```powershell
$env:MUSIFY_CHECK_DASH = "$env:TEMP/musify-recovery.m4a"
ffmpeg -f lavfi -i "anoisesrc=color=pink:duration=300:sample_rate=44100:amplitude=0.01" -ac 2 -c:a aac -b:a 160k -movflags +faststart $env:MUSIFY_CHECK_DASH
cargo test device_recovers_without_server -- --ignored --nocapture
```

To test with a Windows audio device, build the test executable with
`cargo test --no-run`, copy it beside the packaged helper in a scratch directory,
set `MUSIFY_CHECK_DASH` to an AAC M4A longer than five seconds and run the test
executable with `device_playback_and_server_fallback --ignored --nocapture`.
This muted test uses a local HTTP fixture for fallback and a live YouTube
track with an unreachable fallback for direct playback.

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
| `src/audio/` | Playback's audio path: the M4A's fragments (`mp4.rs`), AAC decoding (`aac.rs`), the decoded music waiting for the device (`ring.rs`), the equalizer's filters and the volume (`filter.rs`), the track playing through Rune's `AudioOutput` (`engine.rs`), a wait-free tap on what the device is about to play (`tap.rs`) and the spectrum analyser that reads it (`spectrum.rs`). See "Playback" and "The analyser" below. |
| `src/player.rs` | The queue, the current track's engine, moving through the queue, fetching ahead; the web's queue edits, shuffle, repeat and volume curve. |
| `src/equalizer.rs` | The equalizer as numbers (bands, presets, RBJ coefficients, the response curve, the preamp that keeps it from clipping) and its settings, kept in `%APPDATA%\Musify\equalizer.json`. |
| `src/now_playing.rs` | The Now Playing sheet's state: open, panel, the lit lyric, a queue drag, the sleep timer, the backdrop painter (its four styles, "Theo nhịp" reading the analyser). Relax mode's backdrop is a second painter of the same kind. |
| `src/relax.rs`, `src/relax/` | Relax mode, "Chế độ thư giãn": the state (on, the circle that opens it, arranging, the menus, a drag, idle, each widget's own state) and what keeps it alive from `app::poll` (`relax.rs`); then the pure parts, each with the web's tests: the grid, widgets and presets (`layout.rs`), where cells are in the window and what a drag means (`geometry.rs`), the layout per window shape kept in `%APPDATA%\Musify\relax.json` (`store.rs`), the time in a zone and in words (`clock.rs`, `clock_words.rs`), the lunar calendar (`lunar.rs`), the month grid (`calendar.rs`), the breathing guide and focus timer (`rhythm.rs`), today's tally (`today.rs`), the wave's maths (`wave.rs`), its CPU painter (`paint.rs`) and one widget's drawing and pacing (`wave_widget.rs`), the focus timer's chime (`chime.rs`). |
| `src/views/relax/` | The screen: the scene, backdrop, grid, widget frames and arranging controls (`mod.rs`), the toolbar in the titlebar band (`toolbar.rs`), the add, preset and option menus (`menus.rs`), the widgets of time (`time.rs`) and of music (`music.rs`), and the Lucide icons they use (`icons.rs`, generated from `lucide-react`'s data). |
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

**Âm lượng cân bằng** defaults on. `src/player/loudness.rs` asks for
`/api/loudness/:id` on a remote play and after a download, then retries a pending
measurement after 6, 10 and 19 more seconds. It keeps the last 2,048 corrections
in `loudness.json` for offline playback. The slider and mute use their own short
fade. Only the per-track correction glides in slowly when it arrives late.

The client decodes the music itself, so it can go through the equalizer (`src/audio/`):

- `stream::open` (on a worker) makes Rune's `HttpRangeStream` over ureq: HTTP `Range` requests
  with the session as a Bearer header, 64 KiB chunks read one ahead, kept by `audio::ahead`. The local server is reached over IPv4: it listens on
  IPv4 only, and Windows takes two seconds to give up on `localhost`'s first address, `::1`,
  which made every track start two seconds late in development (the API's client still pays
  it once per connection).
- `audio::mp4` reads the server's `?fmt=m4a` file, YouTube's DASH audio: a fragmented MP4 whose
  header (`ftyp`, `moov`, `sidx`) is about a kilobyte, then a `moof` + `mdat` per ten seconds.
  Playback starts once the first fragment is in. A seek goes straight to the fragment the `sidx`
  names, by byte range; without a `sidx` it reads fragment headers on from the nearest one read.
  The server zeroes the lengths in the header; the `sidx` gives the exact length, which the bar
  uses (the catalogue's until it is read).
- When YouTube offers the audio alone nowhere, the server's last resort is the track's 360p video
  file (itag 18). That file is an unfragmented MP4 with video and AAC-LC audio in turns, and its
  `moov` lists every frame and may sit at either end. `audio::mp4` reads the audio track's frames
  from that table (`stts`, `stsz`, `stsc`, `stco`/`co64`), finding the `moov` by box headers
  wherever it is. A seek goes to the frame, starting two frames early so the decoder's overlap is
  whole.
- `audio::ahead` keeps what has arrived in memory (12 MiB cap) and fetches two minutes past the
  decoder on a thread of its own. The server can hold a request for up to 15 s, and Rune drops its
  cache when a file changes; neither touches music that is already here. A seek interrupts a read
  that is waiting.
- A stream that breaks off is opened again by the decoder thread (`Decoding::reopen`, three times a
  track) while the ring plays on, so it is not heard if the server answers within about 15 s. The
  case this is for: the server finds the track's second address is another file, the 360p video.
  What the engine cannot go on from (a lost sound device) has the player open the track afresh
  (`may_recover`). A track that cannot play at all is passed over with a toast, at most three in a
  row (`passes_over`). When the server answers 503 to a track's first request it has already
  tried every way to get the audio: that is final at once (`stream.rs`; Rune would ask again for
  35 s), and the player shows the server's own reason.
- `stall_tests.rs` plays real music against a server that stalls and switches files. It is run by
  hand, and is heard on the speakers.
- `src/diary.rs` writes `%LOCALAPPDATA%\Musify\playback.log`: each time the music ran dry, a
  stream broke off, or the app failed. It is the first thing to read after a report of stutter.
- `audio::aac` decodes AAC-LC with `symphonia-codec-aac` (pure Rust, stereo out).
- `audio::ring` holds about fifteen seconds of decoded music ahead of the device, numbered by frame.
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

### The analyser

`src/audio/spectrum.rs` gives the visuals what the web's `AnalyserNode` gives them (`audioGraph.ts`: `fftSize` 2048, `smoothingTimeConstant` 0.82, the default -100 to -30 dB): 1024 bytes, 0 to 255, each the level of a band `rate / 2048` Hz wide, so `features/relax/wave.ts`'s `bandLevel` and the player backdrop's pulse are ported with their maths unchanged. It follows the Web Audio spec's recipe (Blackman window, α = 0.16, magnitude over N, smoothed in the linear domain, `20·log10`, `floor(255 / 70 · (dB + 100))`).

- **Where it listens.** `Feed::render` (the device's render callback) writes what it hands out, after the equalizer, the volume and the fades, mixed to one channel, into `audio::tap::Tap`: 16384 atomic words and one atomic counter. The callback never locks or allocates for it, and nothing in the callback waits for anyone. The tap is numbered by the output's own frame index (`AudioRenderInfo::frame_index`), the count `AudioPosition::heard_frames` uses, so reading "the 2048 frames before what was heard" reads what the speakers play now, the device's 50 ms buffer left out, and a pause's rollback writes the same frames in the same places.
- **Where it computes.** On the window's thread, when a visual asks (`Playback::spectrum(now)`, one reading a frame however many ask, like the web's analyser within a render quantum): a 2048-point transform is some 40 µs, and while no visual is up nothing is computed. The web smooths once per read at 60 a second; reads here are 30 or fewer a second, so the smoothing is scaled to the time between reads (`0.82^(seconds × 60)`), and the time constant is the same at any rate. Paused, loading or ended it reads silence and the levels fall away as the web's do, to exactly zero within about a second and a half.
- **The FFT** is a hand-written radix-2 (a table and a forty-line loop, checked against a direct transform in the tests) rather than `rustfft`/`realfft`: the size is fixed, the whole cost is tens of microseconds, the exe and `Cargo.lock` grow by nothing, and `Cargo.toml` stays untouched for the other branches.
- **Checking it.** Debug builds print `musify: spectrum at … s: bass …, voice …, highs …, loudest bin …` once a second while a wave widget is on the screen: headless runs play on Rune's silent output, whose render callback still runs, so the numbers move with the real music and fall to zero a second after a pause.

### Relax mode

`apps/web/src/features/relax` and `design/relax.ts`, ported. The page is not drawn while it is on (the web hides it with CSS; here `State` keeps everything, and the page's own scroll offset is kept by its viewport and given back). It opens and closes as the web's circular reveal: while it runs, both scenes are drawn (`views::view`), the upper one with a round hole growing in it (`El::cutout_circle`, which draws that subtree in an isolated layer, so its glass sees the layer's own aurora).

- **What repaints, and how often.** The clocks' seconds once a second (once a minute when no widget shows seconds); the backdrop's picture 6 times a second while it drifts and 30 while it follows the music; a wave widget's 30 a second while it moves (the orb's 15, at one pixel to a point; 8 with motion reduced), and none once it has settled to its still line; the breathing guide when its count turns over (its circle is a `Sequence`, with no view to rebuild); a thin clock's colon and the vinyl are sequences at 6 and 15 frames a second. A wave is a CPU picture (`paint.rs`, additive blending, gradients along a stroke: things Rune's vector shapes do not do) shown as `Pixels`, so painting it rebuilds nothing. While the window is not the one in front the backdrop, the waves and the pulse hold where they are; the clocks go on, and so does the app's own aurora behind the screen, which holds while the screen's backdrop covers it (`Relax::covers_field`).
- **One grid for the pictures.** Every frame redraws all the glass (about 7 ms of the process's CPU with a screen of widgets, whatever little changed), and Rune polls the window 30 to 150 times a second, far more often than it draws. So a picture is made once per cell of a clock (`wave_widget::due`, `Backdrop::cells`: a new cell has begun since the last picture), the cells of the slow ones begin on the lines of the fast ones' (1/30 s), and the frame is asked for just after a line (`relax::next_cell`): the backdrop's sixth of a second is made in a poll that makes a wave's picture too, and costs no frame of its own. Asking "a tick after the last picture" instead gave 40 frames a second for a 30-a-second wave.
- **Marks.** 430–439: the toolbar, the menus, and the widgets' glass (eight marks shared by up to sixteen widgets: `glass.rs` does not look at marks, they are Rune's names for slots).
- **Not synced.** The layout and the backdrop choice are per computer (`relax.json`), as on the web.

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
  awareness at startup. The version is written out in `Cargo.toml`, the `.rc`, the manifest,
  `installer/musify.iss` and `scripts/package.ps1`: bump all five together.

### Automatic updates

From 0.3.0, installed release builds check the latest 20 GitHub releases at startup
and every six hours. They retry a failed check after 30 minutes. Debug, tooling,
portable runs and builds with a `MUSIFY_SERVER` override skip the check.
`src/update/release.rs` selects a strictly newer stable `windows-vX.Y.Z` tag and
its exact installer URL. The downloaded length and SHA-256 must match the asset
metadata and the hash in the release notes. The updater trusts the repository
publisher. These checks do not provide independent publisher signing.

A verified installer runs silently on normal exit. Settings also offers an
immediate restart while the app is idle. Only that action passes
`/MUSIFYRESTART=1`. Check `playback.log` for update results.

### Installer

```powershell
winget install --id JRSoftware.InnoSetup -e   # once
apps/desktop/scripts/package.ps1               # dist exe + installer
apps/desktop/scripts/package.ps1 -Profile release -SkipBuild
```

`installer/musify.iss` (Inno Setup 6) installs per user — no admin: `{localappdata}\Programs\Musify`,
a Start menu shortcut, an optional desktop shortcut (task, checked by default), an Apps &
features entry with uninstall, and it launches Musify after install (not on a silent install).
It closes a running Musify before replacing the executables. Setup works offline.
Packaging downloads the pinned helper, its source archive and GPL text once into
`target/playback` and checks SHA-256 on every build. Update the version and asset
digests together in `scripts/package.ps1`. The helper ships with each app update.
For a portable build keep both executables together. Plain Cargo builds without
the helper fall back to the server.
Output: `installer/output/Musify-Setup-<version>.exe` (git-ignored).

Publishing it, once the owner asks: a GitHub release on `huuunleashed/Musify` tagged
`windows-v<version>` (the repository also holds the web app and the server), the installer as
its asset. Pass `--repo` every time, since `gh` in this checkout otherwise resolves to Aurora's
repository:

```powershell
gh release create windows-v0.2.0 apps/desktop/installer/output/Musify-Setup-0.2.0.exe `
  --repo huuunleashed/Musify --target <commit> --title "Musify cho Windows 0.2.0" `
  --notes-file notes.md --latest
```

Write the notes for someone who has never seen Musify, in Vietnamese:
- What Musify is, what the app does and how to install it.
- The SmartScreen warning (the installer is not signed) and the SHA-256.
  The updater reads exactly one line in this format, with the actual 64 hex digits
  between backticks — `` SHA-256 của bộ cài: `HEX` ``.
- Not the project's own history: "the features the client lacked" means nothing to a downloader.

Then download the asset anonymously and compare its hash.

### Size and memory

Measured on this machine (RTX 3050 Laptop GPU, a 2560×1440 display at 100 %), local server,
signed in, home page loaded, with `scripts/measure.ps1` and 5 s samples. Single runs of the
same exe vary by tens of MiB (the shipped build below read 196.3, 184.6, then 139–146 MiB within
an hour), so compare builds alternately, several runs each. The high readings have come on
the first launch after a pause, with the CPU still above 0 % at the sample: the page was not
yet at rest.

| | exe size | private memory at rest |
| --- | --- | --- |
| dist from `Musify-Setup-0.2.0.exe` (ed767b6: settings, admin, Conclude, notices, downloads, import, Listen Together, relax mode), not measured at rest | 36,772,352 B (35.1 MiB) | — |
| installer (`Musify-Setup-0.2.0.exe`, ed767b6) | 14,805,026 B (14.1 MiB) | — |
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

Relax mode and the analyser (2026-12-11), the release exe (`cargo build --release`) in a real 1280×820 window on the 2560×1440 display at 100 %, signed in to the local server, volume low, 15 s samples of the process's CPU (percent of one core, all threads) after a 30 to 50 s settle, by a script that clicks through the window's UI Automation tree (every element's key is its `AutomationId`: `settings-button`, `rx-*`); another window maximised over it for "behind":

| State | CPU (desk layout) | CPU (all the wave styles at once) |
| --- | --- | --- |
| relax mode, nothing playing, in front | 4.2–4.7 % | 4.0 % |
| the same behind another window | 0.1 % | 0.0 % |
| a track playing, in front, pointer still | 15.7–19.9 % | 40.6 % |
| the same behind another window | 4.8–5.6 % (the playback itself) | 2.9 % |
| paused, in front | 4.2 % | 3.7 % |

Before the pictures were put on a grid and the covered aurora held, the same layout read 11.9 % (nothing playing), 23.3 % (playing) and 11.9 % (paused), and 13.3 / 29.5 % under `frame-profile`. A frame costs about 3 to 4 ms of the window's thread (most of it encoding the glass) and some 4 ms more in other threads (the GPU driver's), so the playing figure is the 30 pictures a second; the layout with every style at once is five moving widgets and nine pieces of glass. Painting a picture takes (610×150 point widget, release, 1 pixel to a point) 0.4 ms for the wave and silk, 0.6 for the mirror, 1.0 for the bars and 2.5 for the orb, which is why the orb is drawn at half the rate; at 2 pixels to a point the others cost 4 times that. The same exe without `src/relax*`, `src/audio/spectrum.rs` and `tap.rs` is 44,291,584 B; with them 45,509,632 B (+1.2 MB, no new dependency, no new file embedded: the lunar tables and the icons' outlines are code).

## Bumping Rune

Rune is pre-release. Every Rune line in `Cargo.toml`, the dependencies and the whole
`[patch.crates-io]` block, uses one URL and one `rev`. To move: read `Cargo.toml` at the new
rev, copy its patch list, change every `rev`, build, and check for `Patch … was not used`.
