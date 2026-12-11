# Porting a web feature to the Windows client

The owner's rule: the Windows client looks and behaves like the web app (`apps/web`), adjusted
only where a desktop window asks for it, plus features the web cannot have. So every feature
starts from its web source, not from a blank page. Read `README.md` here first.

## Before writing

1. Read the web feature end to end: the page or component (`apps/web/src/features/<x>`,
   `player`, `library`, `shell`), its store, its API calls (`apps/web/src/lib/server.ts`
   users), and `docs/api-contract.md` for the endpoints.
2. Note its layout in points (Tailwind: `size-10` = 40, `gap-2` = 8, `px-4` = 16,
   `rounded-full`, `text-sm` = 14, `text-xs` = 12, `max-w-2xl` = 672), its colours (tokens in
   `apps/web/src/design/themes.css`, already in `src/theme.rs`), its glass variant, its motion
   (springs in `motion/react` calls), its Vietnamese strings word for word, its empty, loading
   and error states.
3. Read the Rune API you need at the pinned revision (`~/.cargo/git/checkouts/rune-*/ae4d8bc/`
   `crates/rune/README.md`, `examples/`). Do not guess method names: grep them.

## How a page fits

- A page is a module in `src/views/` with `pub fn <page>(s: &State, width: f32) -> El`.
  Add a `Route` variant in `src/app.rs`, a match arm in `views::page`, and an entry in
  `views/nav.rs` `ITEMS` only once the page is real (the web nav lists only built pages).
- Its state is one struct in its own module (`src/<feature>.rs`), held as one field of
  `State`. Background work uses `rune::Latest` (set its waker in `app::setup`) and is taken
  in `app::poll`; keep the poll code in the feature module (`pub fn poll(s: &mut State) ->
  bool`) and call it from `app::poll` with one line.
- API calls go in `src/api.rs` with serde types, blocking, called only from workers.
- Artwork: `s.art.want(&api, url, Size::…)` when the data arrives (in poll), then
  `ui::cover(s, url, size, radius, Size::…)` in the view. Pick the `Size` whose points
  (`art.rs`) cover the largest the picture draws there: `Thumb` for rows, `Quarter` for a
  mosaic's quarters, `Tile` for cards, `Cover` for a page's hero and the player. Pictures are
  kept as the centred square, so draw them square with `SurfaceFit::Fill`.
- Glass: `views::glass_panel(mark, radius, Variant::…)` with the variant the web uses there
  (`glass_panel_with(…, Optics::with(bezel, refraction))` where the web passes `optics=`), and
  a mark of its own in `glass::mark`. Glass is for chrome and a few surfaces, never for every list item.
- Keys: every interactive element gets a stable `.key(…)` (scripts and tests use them), a
  role and a Vietnamese label.
- Pure logic (parsing, merging, formatting) lives in plain functions with `#[cfg(test)]`
  tests next to them.
- A new `Route` also needs an arm in `catalog.rs`'s three `match`es on the route (`arrive`,
  `want_page_art`, `retry_page`); the compiler lists them.
- Focus: when a focused form goes away (signed in, signed out), call `tx.blur()`, or Rune
  moves focus to the next focusable element and draws its ring there. To focus a field on a
  page a press opens, `tx.focus_when_shown(key, false)` in that handler (`.autofocus()` did
  not take there). A field whose state is an `Option` (a dialog, an in-place editor) binds
  with `on_edit_opt`, so an edit arriving as it closes does not bring it back.
- Toasts: `s.toast.show(…)` (`src/toast.rs`, drawn by `views::toast`). Code that holds only
  part of the state (the account page's outcomes) leaves its message for its poll to hand on.
- Files: Rune's `native-file-dialog` feature is on (Windows' own Open dialog):
  `tx.open_file(FileDialogOptions { … }.filter(…), |s, result, tx| …)`.
- Sound: the client decodes and plays the music itself (`src/audio/`, README "Playback"), so a
  feature that changes what is heard or reads it (the equalizer, a visualiser that wants the
  spectrum, crossfades) works there. The device's render callback (`Feed::render`) runs on
  Rune's audio thread: hold locks briefly, allocate nothing, and let changes glide
  (`audio::filter`). The player's state for the views stays in `Playback`.

## Settings, colour and the look

- A view takes every colour from `s.theme` (`bg`, `text`, `text2`, `text3`, `hover`, `press`,
  `line`, `accent`, `on_accent`, `surface`...). The theme is made again when the listener
  changes the scheme, so a literal colour breaks one tone: write `t.text`, not
  `Color::WHITE`. Where a view must differ between a dark and a light page (a pane that is
  ink on dark and white on light), match on `t.tone`; the search page's genre tiles and the
  equalizer's faders do. Check every new page in a light scheme as well as the dark one:
  seed `settings.json` in the scratch app data (`{"theme":{"mode":"paper"}}`) and render.
- Glass takes the scheme, clarity and tier from `glass::Look`, so a glass surface needs
  nothing of its own. `views::glass_panel` reads the scheme for its shadow.
- Nothing that holds glass may fade in as a group. Every element mounted after a click fades
  in by default, a fading element is an isolated layer, and glass inside one sees only that
  layer: every pane showed black for the length of the fade, then turned to glass. A page or
  full screen is `glass::host_whole` (it lands whole, as the web swaps pages); a dialog's or
  popover's layer is `glass::host` (`Transition::none()`), with the scrim beside the glass, not
  around it, and the glass surface itself carrying the entrance (`lens` applies its own fade).
  The Now Playing sheet only slides for the same reason.
- A setting is a field of `settings::Settings` with a setter that counts as an edit, a line
  in `to_json`/`load`, and, if the web syncs it, a key in `to_doc`/`apply_doc`. The pure rule
  (parse, clamp, resolve) goes in the matching `settings/*.rs` with a test. A view changes a
  setting from a handler (`s.settings.set_clarity(v)`); `appearance::poll` does the rest. Sliders
  change a setting every frame, so keep per-change work out of the setter.
- The controls are in `views/controls.rs` (`segmented`, `range`, `pill_button`, `group`); a
  preview is `views/mini_app.rs`. Keys carry a prefix when the same control is in two places
  (`menu-glass-clarity`, `settings-glass-clarity`): two elements with one key make scripts and
  focus find the wrong one (the Now Playing backdrop and its settings button were both
  `np-backdrop`).
- The OS's caption buttons cover the top right 140 x 72 pt of the window: put nothing
  pressable there, even inside the Now Playing sheet.
- Loops that only move something (a wallpaper's drift) are a `Sequence` of `Beat`s with
  `.repeating().fps(5.0)`, not a repaint in `poll`: no view rebuild, a few frames a second.
  A scale about a chosen `origin` is a scale and a shift together.
- A `Latest` with `.debounce` is for work that follows a drag or a resize (the wallpaper at
  the window's size); a worker that decodes a picture hands the decoded copy back so the next
  request starts from it.
- A picture on the screen is made for the window's own shape on a worker; an `El::pixels_fit`
  with `SurfaceFit::Fill` covers its box, and `pixels_wrap` places a picture at any rectangle.

## Rules

- Interface Vietnamese, exactly as the web app words it; code, comments, docs in English.
  Comments say why, not what.
- Never fake a feature: if it is not built, it is not in the UI.
- Touch only your feature's files, plus the one-line hooks above in `app.rs`, `views/mod.rs`,
  `views/nav.rs`, `api.rs`, `ui.rs` (append; do not rewrite what is there).
- No new dependency unless the feature cannot be done without it; say why in the commit.
- When the web behaviour cannot be matched (Rune lacks something), do the closest honest
  thing and write it down under "Missing in the Windows client" in `docs/STATUS.md`.

## Check before you stop

```powershell
cargo fmt --manifest-path apps/desktop/Cargo.toml
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml
```

Then look at it: start the local server (`npm run dev:server` from the repository root, if
port 4000 is not answering already), and render your page headless with real data:

```powershell
apps/desktop/target/debug/musify.exe --realtime --script s.json --snap out.png --at 10 --size 1280x820
```

Read the PNG and compare it with the web page. Fix what differs. `--tree tree.json` dumps the
element tree with rectangles. Throwaway accounts: `node apps/server/scripts/qa-accounts.mjs
create` (passwords in `musify-qa-accounts.json` in the temp folder; never print them). Headless
runs use Rune's in-memory credential store, so a scripted run always starts signed out and
signs in through the dialog (`type` sends a character every 35 ms: leave room before the next
event, or give it `"wait_s"`). The server takes 15 sign-ins per 15 minutes per address, shared
by everyone testing here: sign in once per run, and render signed-out pages where you can.
`RUNE_DIRS_ROOT=<folder>` keeps a run's library and sync files off the real `%APPDATA%\Musify`.

Scripted runs, learnt on the account page:

- One sign-in, many pictures: `--out DIR --start 1 --fps 10 --every 10 --frames N` writes one
  PNG a second for the whole run. At `--fps 1` the tree only changes once a second, so a tap
  between two frames finds nothing; give taps `"wait_s": 3`. An element outside the window
  cannot be tapped: make `--size` taller (`1280x2200`) rather than scrolling.
- `{"type":"key","name":"a","ctrl":true}` does not select inside a secure field (Rune turns
  selection off there): typing again appends to the password.
- A file dialog is answered by the script: `{"type":"file-dialog","path":"…"}`.
- Seed the library a page reads (play counts: `<RUNE_DIRS_ROOT>/data/Musify/plays.json`) for a
  page that shows listening data.
- Destructive account checks (password, devices, deleting) go on a throwaway account, never
  on the shared QA ones: `POST /api/admin/users` with the QA admin's token makes one already
  approved, signing in to it through the API gives it other devices, and the page deletes it
  at the end. A script that holds a password is deleted when the run ends.

Learnt on the admin page (a page with many parts, forms, dialogs and server data):

- A page that is a set of tabs keeps its routes in the `Route` (`Route::Admin(Tab)`, each tab
  opened with `State::visit`, so Back walks the tabs as the browser does) and its data in one
  module. TanStack Query's behaviour is a small type (`admin::Query`: the data, the last error,
  when it was asked, stale after a change, asked again when a tab opens); every answer comes
  back through one inbox tagged with the account it was asked for. Whatever the web keeps in
  component state (typed text, a filter, an open dialog) is one `Forms` struct, dropped when the
  tab changes.
- Read the server's answers with `serde_json::Value` helpers that mirror the web's `model.ts`
  (`text`, `count`, `time`: anything missing is empty, nothing panics) and test them with the same
  cases as the web's `model.test.ts`. Build bodies with `json!`, or a struct that skips unset
  fields (`#[serde(skip_serializing_if)]`), where the web leaves a field `undefined`.
- Dialogs and lists that drop down go in a function the root view calls
  (`views::admin::overlays`), after the page: a full-window layer (dimmed backdrop, panel with
  `modal`, moving in by `Transition::offset + scale`, `equalizer.rs` is the pattern) or a glass
  panel `anchored_fit` under a keyed element. A modal inside a modal works: list the inner one
  after the outer.
- The web's `<select>` is the browser's list; there is none here. A field-shaped button opens a
  glass panel under it (`admin::Pick`, `select.rs`), with the canvas colour laid over the glass:
  over a dialog the clear glass shows the buttons behind it through the list.
- Layout: `grid_columns(&[GridTrack::new(0.0, 1.0); n])` with `.gaps(row, column)` is CSS grid
  (`minmax(0,1fr)`), and its cells stretch like a grid's; `GridTrack::fixed` for a column of a
  table. A pill is not `self_start()` (that pins it to the top of a centring row). A sideways
  scroller's child is as wide as the scroller until it sits in a `row()`.
- Scripts: a key with an id in it (`admin-user-menu-<id>`) takes the id from a placeholder the
  runner fills; an element made in the run itself is tapped by `x`/`y`. `triple-click` selects
  a field's text to type over it; a password field does not select (see above).
  `wait_s` on a tap waits for the element. Every run signs in, and the server allows 15 sign-ins
  per 15 minutes for everyone testing: plan the runs.

Learnt on downloads, import and library transfer (work with files, the disk and slow networks):

- Downloads live under `AppDirs::state()` (`%LOCALAPPDATA%\Musify\downloads`); under
  `RUNE_DIRS_ROOT=<root>` that is `<root>/state/Musify/downloads`, the library is
  `<root>/data/Musify`. Point `APPDATA`, `LOCALAPPDATA` and `RUNE_DIRS_ROOT` at scratch folders
  and the installed app's downloads are never touched.
- Watching a download needs a slow one: a small Node pass-through on another port that throttles
  `/api/stream/` (and delays `/api/search` for the import's progress), with the run's
  `MUSIFY_SERVER` pointed at it. The real server is only read. `MUSIFY_SERVER=http://localhost:4999`
  (a closed port) is how a run goes offline; the client's own log then fills with "network error"
  lines and a downloaded track plays all the same.
- A worker that is still going when a scripted run ends leaves its `.part` file: the next launch
  sweeps it, which is also the check that half-written files are handled.
- A script answers Windows' Open and Save dialogs with `{"type":"file-dialog","path":"…"}`, a
  second after the tap that asked. The settings page is taller than 820 pt: run with
  `--size 1280x2400` to reach its buttons. A row far down a list (a chart's 15th) needs the same.
- Every headless sign-in adds a device to the account's "Thiết bị đang đăng nhập": use the QA
  listener and end the extra sessions afterwards. Signing in also brings the account's library and
  settings (a light scheme, say) into the scratch folder, which shows a page in another scheme
  for free.
- A page whose content sits under a `col().gap(24.0)` (the library's) gets the web's margin from
  that gap: `mt-8` on the web is `.mt(8.0)` there, not 32.
- The web's `<details>` is a button with a chevron and an `expanded` state; its `font-mono`
  textarea is `Family::Mono` (Windows' Cascadia Mono or Consolas) in an `auto_grow` field.
- Never write a Rust file from a Windows Python script without `newline=''`: text mode turns every
  line ending into CRLF and the files show as changed throughout.

In a separate worktree, seed its `apps/desktop/target/debug` with a copy of the main
checkout's before the first build, so Rune is not rebuilt (a few minutes); its own target
folder keeps your builds and your `musify.exe` apart from anyone else's.

Commit on your branch with a message that says what the feature is, and list in your final
report what you verified by looking, what you could not, and what you left out.

Learnt on Musify Conclude and the notices (a full-window page with its own motion, a picture
made of elements, a poll that keeps running):

- A page that is not a column (a deck that fills the window) is drawn by `views::view` in place
  of `page`; its `Route` still needs the page's key arm. It listens on its own root element:
  `on_wheel_handler(WheelHandler::new(..))` takes the wheel (return `true`; a notched wheel's
  `dy` is negative going down) and `on_drag` follows a drag (`Phase::Down/Move/Up`, `d.dx`).
  Keys go through `views::on_key` (the arrows would otherwise seek).
- Card motion: `rotate_y` with `perspective`, `scale` and `offset`, each with its own
  `*_motion(Curve::tween(..))`, spring on their own when their values change between frames;
  a drag's moves are instant. Keep one glass lens on a page and put it as a sibling behind the
  content, appearing once the card is at rest: inside a turned layer a lens sees an empty
  backdrop. `Sequence` wants a `&'static [Beat]` (no window-sized drift): put `.fps(10.0)` on a
  slow loop, or the window never rests.
- Figures that count up and bars that grow are plain functions of the seconds since the page
  came to the front (`conclude/motion.rs`), drawn each frame while they move (`poll` returns
  true and `tx.wake_after`); a page not yet seen shows them empty, one seen shows them whole.
  Charts are `canvas_with(|size, scale| Shape)` with path strings built from the size it got.
- A picture to save or share: build it as elements at a fixed size in its own units (divide by
  `Tx::scale()` so the capture is the same pixels at every display scale), mount it off the left
  edge only while it is read back (`tx.capture_subtree(key, ..)` in the handler that mounts it),
  then `Pixels::to_rgba` and `rune::ClipboardImage::from_rgba(..).png()` on a worker. Save with
  `tx.save_file(FileDialogOptions { file_name, .. }.filter(..), ..)` (a script answers it with
  `{"type":"file-dialog","path":".."}`), copy with `tx.copy_rich_then(ClipboardContent::new("")
  .with_image(..), ..)`. Lines are placed by their baselines, as a canvas places text: a line box
  `LEAD` times the type tall, calibrated by measuring the saved picture.
- A headless run captures on the CPU, which draws glyphs above about 96 px wrongly (the year
  on the poster comes out half missing). Check a capture in a real window instead: run
  `musify.exe --window-script s.json` with the scratch app data and `MUSIFY_SERVER` pointed at an
  address nobody listens on (no saved session: signed out, nothing of the owner's touched), press
  "Sao chép ảnh", read the clipboard with PowerShell (`[Windows.Forms.Clipboard]::GetImage()`),
  and kill only your own process.
- Script events worth knowing: `wheel` (`dx`, `dy`, at `x`/`y` or a `key`), `drag` (`dx`, `dy`,
  `dur`, from `x`/`y` or a `key`), `key` names `Right`, `PageUp`, `Home`, `End`. A tap on a key
  whose element is scrolled out of view fails the run: pick an option that shows.
- Test pictures: serve generated covers from `python -m http.server --bind 127.0.0.1` and put
  those addresses in the seeded `play-log.jsonl` (`id`, `at`, and `track` on a track's first line),
  so a run never asks YouTube for anything.
- Polling that outlives pages (`notices::poll`): one timer per feed (`due`), asked only while the
  window is in front and at once when it comes back, an answer tagged with the account it was
  asked for, a failed poll saying nothing.
- Glass marks: the mood and genre tiles take `GENRE_TILE` plus 0, 100 and 200 (100–399), so
  every feature takes its own block of ten above them (Conclude 400–409, notices 410–419,
  Listen Together 420–429, relax mode 430–439; the list is on `glass::mark`). Two features
  that shared numbers would trade their glass.

Learnt on Listen Together (a socket that outlives pages, a second person in the room, a player
that something else steers):

- A long-lived connection is a worker with an inbox, as a poll's HTTP is, but it also takes
  frames from the window: `rooms/socket.rs` waits on the socket for a short tick and then sends
  what the window queued through a channel. Every event carries the id of the connection it came
  from, and `poll` drops what a replaced connection says. Reconnect timers, pings and the like
  are `Option<Instant>`s the poll compares with now (`tx.wake_after` for the next one), not
  threads.
- When a feature must steer the player, do not teach the player the feature. `player/shared.rs`
  is the pattern: the feature hands the player a small `Hold` it refreshes when its own state
  changes, the player asks `Link::intercept` before an action and writes a `Note` after one, and
  the feature reads the notes at the start of the next frame (`rooms::poll`). The instruction the
  other way (`Playback::follow`) never writes a note, or the room would answer itself.
- Parse everything that arrives from the network before trusting it (`rooms/protocol.rs`:
  `serde_json::Value` readers that drop what does not hold up, the web's own cases as tests),
  and port the pure state transitions (`rooms/state.rs`, `sync.rs`, `mentions.rs`) with their
  tests before any view. A `TextEdit` keeps byte offsets: where the web's text code counts UTF-16
  units, the port's tests need the byte positions ("ơi " is four bytes).
- Text that wraps inside a `row()` needs `.shrink().min_w(0.0)`, or it runs past the row's edge
  (a chat line with a long title was cut off on both sides). Rune has no text alignment: a centred
  line is a `justify_center` row around the text.
- A second member for a headless run: `apps/server/scripts/room-peer.mjs` (it reads the owner's
  password from `apps/server/.env`). Start it, wait a moment (its control
  port is not listening the instant it says "peer ready"), and `/quit` it at the end: it deletes
  its account. Its start counts two sign-ins (the owner's and its own) against the server's 15 per
  15 minutes, on top of the client's: plan the runs.
- To drive both in one run, a small orchestrator starts the peer, fills the client's script (the
  peer's room code becomes a key), starts the client with `--realtime` and a frame sequence,
  reads the client's stderr as it comes and times the peer's actions from lines in it
  (`musify: room joined AUR-123 … as a member` → pause the track two seconds later), and
  collects the peer's `/state` at the moments that matter. The script's clock and the wall clock
  differ by a second or two (start-up), so trigger on lines, not on seconds. A tap whose key is
  not on screen ends the run: give each tap a `wait_s`, and build the run from keys you know (a
  chart's first row is the leader's hero, `charts-play-lead`; the rows start at `charts-1-<id>`).
- Debug builds print `musify: room …` lines (see README, "Listen Together"): a follower's every
  step with where the room and this player were is the evidence for sync.

Learnt on relax mode and the analyser:

- A second whole screen is a `Scene` (`relax.rs`), not a page: `views::view` draws the page, the
  screen, or both while a reveal runs. The round reveal is the upper scene wrapped in
  `El::cutout_circle` (it draws that subtree in an isolated layer with a hole in it), so each
  scene must carry its own backdrop: glass in an isolated layer sees only that layer.
  Pin both scenes over the window: `el()` is a row, so unpinned they sit side by side, and the
  one that stays slides across as the other comes or goes. A scene that mounts again under the
  circle (the page, on the way out) mounts whole (`glass::host_whole`), or it fades in from
  black.
- The rule on glass in a fading group ("Settings, colour and the look") holds here too: the
  screen's root is `glass::host`, its backdrop and grid land whole (`instant_entrances`), and a
  glass surface that must move in carries its own entrance
  (`.transition(Transition::offset(..).fade_last(0.01))`).
- What repaints is a decision. `Pixels::set` repaints without rebuilding the view, and
  `Tx::wake_after` asks for the next picture: a painter that moves slowly (a drifting
  backdrop) should be asked a few times a second, not every frame, and stop while the window is
  not the one in front (`s.window_active`). Count the work per second per widget before adding a
  `Sequence`; a `Sequence` runs for as long as the element is on the screen.
- The window is polled far more often than it draws (30 to 150 polls a second here), so "paint when a
  tick has passed since the last picture" paints at whatever poll comes next, and two painters
  with different ticks each add frames. Paint once per cell of a shared clock instead (a new cell
  began since the last picture), with the cells of the slow painter beginning on lines of the
  fast one's, and ask for the frame just after a line (`relax::next_cell`). Count frames from
  the `frame-profile` log (`wakers`, `asked`, `dt` between frames) before and after: a frame
  that glass is drawn in costs 7 ms of the process whatever changed in it. A page that is hidden
  behind another screen must stop its own animations (the app's aurora does while relax mode's
  backdrop covers it).
- Pictures that do things Rune's shapes do not (a stroke with a gradient along it, additive
  blending) are drawn on the CPU into a buffer and shown as `Pixels`; size the buffer to the
  widget, not the window.
- Sound-driven visuals read the analyser (`Playback::spectrum(now)`, see "The analyser" in the
  README) once per frame and ask for a frame only while music plays: paused or silent, the levels
  fall to zero and the visual stops asking.
- Keys that must work "anywhere nothing takes them" (`T`, `Esc`) go through `views::on_key`, which
  runs only when no text field has focus, so a script that types a `t` before anything is
  focused opens relax mode: focus a field first, or sign in with the relax screen's own
  "Phát Yêu thích".
- An idle screen hides its toolbar and pointer: a scripted run must `move` the pointer before it
  taps a toolbar key.
- Real-window checks without a mouse: the window's elements are in the UI Automation tree with
  their key as `AutomationId` (`rx-arrange`, `settings-button`, ...). A script finds one, takes
  the centre of its `BoundingRectangle` and clicks there (`SetCursorPos` + `mouse_event`), after
  making sure the window is in front: not every element offers the Invoke pattern, and the
  tree is slow to appear on a fresh window, so look again for a few seconds. To leave the
  owner's cursor alone, post `WM_MOUSEMOVE`, `WM_LBUTTONDOWN` and `WM_LBUTTONUP` to the window
  instead, and grab frames with `PrintWindow(hwnd, hdc, 2)`. Posted key presses do not reach
  the app's keys. An idle relax screen takes the first click to wake its toolbar. To measure a window
  "behind another", open a maximised form from another process and kill it by its id.
- `musify.exe` built with Rune's `frame-profile` feature (add it to the `rune` line of
  `Cargo.toml` for a measuring build, in its own `CARGO_TARGET_DIR`, and do not commit it) writes
  each frame's stages and the places that asked for it to the file named by `RUNE_FRAME_LOG`, and
  switches on `--window-script` for a real window.
