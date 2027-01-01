# Where Musify stands

The state of the work: what is built, the decisions behind it, what is missing, and
what comes next. Update it in the same change as the work it describes, and add a line
to the log at the end. How the pieces fit is in `ARCHITECTURE.md`; how to work is in
`AGENTS.md` and the skills.

## Goals

The owner's brief for the rewrite, still the yardstick for every change:

- Better than the app it came from in every way: modular typed code, performance,
  strong mobile support.
- Real Liquid Glass with actual refraction, a beautiful player, rich motion.
- A Rust server.
- The interface stays Vietnamese. Code, comments and docs are English.

## What is built

| Area | State | Where |
| --- | --- | --- |
| Search, charts, artists, home, playlists and albums, moods and genres | Done | `features/{search,charts,artist,home,collection}`, Rust `browse` |
| Player, queue, lyrics, sleep timer, autoplay, equalizer, volume normalization | Done | `player`, Rust `/lyrics`, `/loudness/:id` |
| Library, playlists, history, import, export | Done, synced to the account | `library`, `sync`, Rust `/import/resolve`, `/me/sync` |
| Audio streaming and cache | Done | Rust `stream` |
| Personalised suggestions | Done | `library/taste.ts`, Rust `/recommendations/personalized` |
| Offline downloads, installable app | Done | `downloads`, `app/pwa.ts` |
| Listen Together | Done | `rooms`, Express `routes/rooms.js` (the last thing on Express) |
| Accounts: sign-in, registration, password reset, devices, profile pictures | Done | `account`, `features/account`, Rust `accounts`, SQLite |
| Settings sync (scheme, accent, glass, wallpaper) | Done | `sync`, Rust `/me/sync` |
| Admin area, announcements, server health, listening rule | Done | `features/{admin,notices}`, Rust |
| Musify Conclude (monthly and yearly) | Done | `features/conclude`, `library/periods.ts`, Rust `/me/plays` |
| Appearance: schemes, accents, wallpapers, looks, motion | Done | `design`, `features/settings` |
| Relax mode (widget grid) | Done | `design/relax.ts`, `features/relax` |
| Liquid Glass | Refraction in Chromium, frost elsewhere | `glass` |
| Deployment | Live: web app on GitHub Pages, server on Railway | `.github/workflows/pages.yml`, `Dockerfile`, `deploy/`, `docs/DEPLOY.md` |
| Windows client (native, Rune) | 0.3.0 includes volume normalization and automatic updates. Feature differences are listed below. | `apps/desktop` |
| Android shell | Removed; to be rebuilt on `apps/web` | — |

Tests: 377 in the web app, 265 in Rust, 5 in Express, 704 in Windows (4 ignored). The smoke test checks 39
things end to end.

## Decisions

Each of these was made on purpose. Change one only with a reason, and record it here.

**Server**

- **Rust is the front door.** It answers the routes it owns and forwards everything
  else, WebSocket upgrades included, to Express. Routes move one area at a time and
  keep their shapes; a deliberate difference is written into `api-contract.md`.
- **rustypipe for YouTube Music metadata**, no Node sidecar. It needs a C compiler
  to build (its JavaScript engine).
- **How a track is fetched.** InnerTube answers in 0.2 s but YouTube only serves
  about the first 65 seconds from that address; yt-dlp takes 4–8 s and serves the
  whole track. Playback starts from the first, the file continues from the second
  in the same encoding, and the join is checked. Result: first audio in about 0.4 s.
  Details in the `rust-server` skill.
- **When the CDN refuses a matching file twice**, use an alternate file already
  found during lookup for the third attempt. A change of encoding always starts
  a new download from byte zero. The player resumes by time. This keeps the
  cache from splicing two files or repeating three failed attempts.
- **Volume normalization** uses one FFmpeg EBU R128 scan per track after the
  cached download finishes. SQLite keeps integrated loudness and true peak
  across cache evictions. Both players lower loud tracks toward −14 LUFS with
  a −1 dB true peak ceiling and never boost quiet recordings. The per-device
  setting defaults on except on iPhone and iPad, where the required Web Audio
  graph can interrupt background playback. A missing measurement leaves playback unchanged.
- **Playlist import** reads YouTube lists through `music_playlist()` first (plain
  `playlist()` fails on YouTube's current response) and "RD…" mixes as a radio.
- **Accounts live in SQLite, in the Rust server** (`MUSIFY_DB_PATH`, `/data/musify.db`
  on Railway). One file on the volume the server already has: no second service to
  run, pay for or reach over the network, and backups are a file copy. One
  connection behind a lock, off the async threads; WAL; migrations numbered by
  `user_version`. If the server ever needs more than one replica this becomes
  Postgres. Supabase mode is gone with Express's account code.
- **Sessions are rows, tokens are short.** An access token is signed with a key kept
  in the database and lasts a day; the device cookie lasts 180 days and only its
  hash is stored. Every request checks the session row, so signing out a device,
  changing a password or suspending an account takes effect at once.
  `ADMIN_SESSION_SECRET` is no longer read.
- **The owner is an account.** `ADMIN_USERNAME`/`ADMIN_PASSWORD` name a real row
  (kind `owner`) that signs in by name, cannot be deleted, demoted or suspended,
  and owns its plays and notices like anyone else. With `ADMIN_PASSWORD` set the
  password can only change on the server.
- **Passwords:** Argon2id for new hashes; Express's scrypt hashes verify and are
  replaced at the next sign-in. Unknown addresses take as long as wrong passwords.
  Password reset answers the same for every address.
- **Express keeps rooms only**, on the loopback address. Rust checks tokens and
  passes the caller to Express in `x-musify-user`; a client's own copy of that
  header is dropped.
- **Express's data is imported once** (`admin-store.json` and the avatar folder),
  marked done in the database, and left in place as a backup.
- **The server runs on Railway** (Hobby plan, billed by use, sleeps when idle,
  Singapore, a volume at `/data`). Hugging Face made Docker Spaces paid, and the
  free 0.1-CPU tiers (Render, Koyeb) cut every song off after a minute because
  yt-dlp needs about 60 s there. Details in `DEPLOY.md`.
- **Cross-site deployment.** The web app reads the server's address from
  `VITE_SERVER_ORIGIN` at build time and sends credentials only then. The device
  cookie is `SameSite=None; Secure; Partitioned`. CORS allows localhost, the
  Capacitor schemes and `CORS_ORIGIN`, nothing else. Rate limits read the client
  address from `X-Forwarded-For` only as far as the configured number of proxies.

**Web app**

- **Local first, synced when signed in.** The library (favourites, history,
  playlists) and appearance settings live on the device and sync to the account:
  each is one document with a revision; the client merges three ways (the last
  synced copy, its own, the server's) and writes with the revision it read, retrying
  on a conflict. A device that never synced merges into the first account it signs
  in to; another account on the same device replaces the local copy. Not synced:
  recent searches, downloads, custom wallpapers, refraction settings, the device's
  play log, the equalizer (it depends on the headphones), relax-mode layouts (they
  depend on the screen). The server also records plays: for the admin figures, the
  yearly Conclude the admin sends, and the listener's own Conclude on any device.
- **Musify Conclude** (was Wrap-Up) has two levels, a month and a year, as the owner
  asked; the all-time page is gone. Signed in it reads the server's plays
  (`/me/plays`, every device), else the device's log. It is a deck of glass cards in
  3D, turned by swipe, wheel, arrows or the dots; only the front card is a lens.
  The home page offers it in December and January (the year) and in the first week
  of a month (the month before). Old `/wrap-up` links and old notice titles still work.
- **Relax mode** (Chế độ thư giãn) replaced Chill mode entirely: a fixed grid whose
  size follows the screen's shape (12×8 wide, 8×8 square, 4×8 tall), one layout per
  shape, kept per device. Widgets are edited by dragging, a corner grip, or the
  keyboard; presets give a start. Notes are deliberately not saved. Widgets come in
  variants (owner, 2026-11-29): the sound wave (Sóng, Dải lụa, Quả cầu, Cột, Đối
  xứng), the clock (Số, Mảnh, Xếp chồng, Bằng chữ, Kim, Vòng), the player (Đầy đủ,
  Gọn, Ảnh bìa, Đĩa than, Chữ lớn) and the lyrics' typeface.
- **The sound wave is made, not sampled** (owner, 2026-11-29): Siri's way. Soft
  bumps under a bell swell, ripple, fade and are replaced; the music (three bands,
  eased) only sets their height; a bell over the width keeps both ends on a straight
  line. The real waveform was tried first, low-passed and lined up frame to frame:
  it still changed by about half its size each frame and looked jerky.
- **Lyrics have a typeface choice** (Hiện đại, Gọn gàng, Cổ điển, Mềm mại, Viết tay),
  per device, in the player beside the lyrics and in Settings; a relax-mode lyrics
  widget follows it or picks its own. Every face has Vietnamese glyphs; the files
  load only when a face is used.
- **Offline is not signed out** (owner, 2026-11-29: an iPhone web app with no network
  signed the owner out, and downloads would not play). A device that held a session
  shows "Đang ngoại tuyến" while the server cannot be reached and picks the session
  up again when it can (on `online`, on return to the app, every minute); the only
  thing kept for it is a mark in localStorage, no token. Downloaded tracks play
  without an account, since they never touch the server.
- **Mood and genre tiles are glass** (owner, 2026-11-29), each with its colour lit
  behind it; YouTube is asked for their names in Vietnamese.
- **Large glass and frame rate:** one big lens at a time, no dispersion on large
  surfaces, no pointer-driven tilt of glass (it lagged), gradient lights instead of
  blur filters behind glass.
- **A play counts after 30 s** (or half a short track). History records at the
  first sound.
- **Listen Together:** followers cannot change track, seek or skip; a follower may
  pause for themselves, and play then means "take me to where the room is". Only
  the host moves the room on at the end of a track. After the shared queue the
  leader's own queue plays, then similar songs. The player knows nothing about rooms;
  rooms drive it through a `SessionLink`.
- **Glass:** one number, clarity, drives tint, blur and backdrop dimming; at 100 %
  there is almost no blur. Owner's defaults: transparency on, clarity 0.95, lens on,
  bezel 27, refraction 50, dispersion 0.1, specular 0.65, light angle 0.
- **Desktop uses the whole screen:** no max widths on content, columns that add up
  as the window widens, two panes on wide screens.
- **Accent colours light the aurora** in their family of hues; "Theo ảnh bìa"
  follows the artwork. The Now Playing sheet always follows the artwork.
- **Wallpaper cover is automatic** until the listener moves the slider: measured
  from the picture against the scheme's tone.
- **No activity heartbeat.** It tells the admin what each listener is doing right
  now; it needs a visible setting before it is turned on.

**Windows client** (`apps/desktop`, owner, 2026-12-10)

- **Native on Rune, not a web view.** The owner wants a music client that opens instantly and
  stays light, with full Liquid Glass and no Chromium inside. Rune (Anomaly's GPU-drawn Rust UI
  framework, pre-release, pinned to one `dev` revision) draws it; Media Foundation and WASAPI
  play the audio. Its own Cargo workspace, so its `[patch.crates-io]` never touches the
  server's.
- **It follows the web app closely** (owner): the same shell (nav capsule at the top, dock at
  the bottom, content scrolling under glass), the same tokens, the same aurora, the same
  pages as they are ported; desktop-only changes where a window asks for them (its own
  titlebar with the nav capsule in it, keyboard, media keys) and features the web cannot have.
- **The glass is the web engine, ported** (owner: the first prototype's rune-fx lens "did not
  look like the web"). `src/glass.rs` runs the web's optics (`optics.ts`: squircle profile,
  Snell at n = 1.5, rim normals, colour split; `glass.css`: blur, saturate, brightness, tint;
  the specular rim) in one shader at an effect slot that copies what is behind it, at the
  owner's Glass Lab tuning, with all five variants and each surface's own optics as the web
  passes them. It refracts on every Windows machine, where the web app refracts
  only in Blink. A change to the web engine is mirrored there.
- **Audio goes through Rune's HTTP range reader** with ureq as the transport: Media Foundation
  given the URL never played the server's fragmented MP4, and Rune cannot send headers to it.
  The session rides as a Bearer header. The player keeps its own clock because Rune reports a
  Windows audio clip's position only when the file states its length, which the server zeroes
  in YouTube's M4A headers.
- **Sessions:** the device cookie lives in Windows Credential Manager, per server address; the
  token stays in memory.
- **Debug builds talk to the local server, release builds to Railway** (`MUSIFY_SERVER`
  overrides).
- **Windows integration** (2026-12-10): SMTC (media overlay + media keys) binds to the main
  window via `ISystemMediaTransportControlsInterop::GetForWindow`, mirrors the web app's
  `mediaSession` handling, and publishes from `app::poll` only on change; one instance via
  `rune::single_instance` (Rune tooling flags bypass it so scripted renders still work);
  the exe carries the web icon as a multi-size resource plus version info (`build.rs` +
  windres), and Rune loads it as the window icon; installs are per-user Inno Setup
  (`apps/desktop/installer`, built by `scripts/package.ps1`). Settled private memory at
  rest on the merged code is ~258–262 MiB after a startup burst (~458 concurrent artwork
  fetches, draining over ~45–85 s); see the desktop README.
- **Sub-agents** (owner): this work is split between Opus sub-agents and Muse Ember through
  OpenCode, each in its own worktree and branch, merged and reviewed here.
- **One library with the web** (2026-12-10): the client keeps the web's library documents
  (favourites, history, playlists; the play counts; each list's view) as JSON in
  `%APPDATA%\Musify` (Rune's app folders; `RUNE_DIRS_ROOT` moves them for test runs), field for
  field in the web's shapes, and syncs `/api/me/sync/library` with a port of the web's engine
  and three-way merge (`src/sync.rs`, `src/sync/merge.rs`). A round runs on a worker with a
  copy of the library; edits made while it runs are merged over its result with that copy as
  the base. Counted plays (30 s, or half a short track) go to `/stats/play` as on the web.
- **Headless runs keep no session:** Rune gives a headless run an in-memory credential store,
  so a scripted `--realtime` run starts signed out and must sign in through the dialog. The
  server allows 15 sign-ins per 15 minutes per address, shared by everyone testing on this
  machine: script one signed-in run, then render pages signed out (the device library stays).

## Missing in the Windows client compared with the web app

Every feature the client lacked on 2026-12-11 is built; what each leaves out is below. Across
the client: track rows do not rise in when a page opens or a list is re-sorted. Pages land whole
so that their glass is never black on its first frames (2026-12-11).

Relax mode ("Chế độ thư giãn", built 2026-12-11, `src/relax.rs`, `src/relax/`,
`src/views/relax/`, with an analyser in `src/audio/spectrum.rs` and `tap.rs`):
- What is in: the eleven widgets and the four presets.
- Arranging: drag, resize, arrow keys, options and remove.
- The idle toolbar, and layouts per window shape (`relax.json`, per computer as on the web).
- The circular reveal, `T` and `Esc`, and the entries in Settings, the settings popover and the
  dock.
- The sheet's "Theo nhịp" backdrop reads the same analyser, which hears what the speakers play,
  after the equalizer.

Where it differs:
- The toolbar sits top-middle in the titlebar band, since the caption buttons hold the web's
  corner.
- The drifting backdrop is redrawn 6 times a second (30 while it follows the music).
- The orb wave is drawn 15 times a second at one pixel to a point. All the waves are drawn on the
  CPU.
- The focus timer's chime is a synthesised two-note sound.
- Not measured: a window at 125–200 % scaling, which per-picture timings say costs noticeably
  more.

Listen Together ("Nghe chung", built 2026-12-11, `src/rooms.rs`, `src/rooms/`,
`src/player/shared.rs`, `src/views/rooms/`): the lobby (public rooms every 15 s, a new room,
join by code or invite link), the invite page, the room (now playing, Hàng chờ, Đề xuất, Trò
chuyện with "@" mentions, Mọi người, Cài đặt, history), the shared queue in the sheet, the track
menu's "Thêm vào hàng chờ phòng" / "Đề xuất cho phòng" and the library's send-a-list, the
nav's "Nghe chung" with its dot. A `tungstenite` socket over `rustls` on a worker (reconnecting
1.5 s to 10 s, six tries; ping 25 s; host heartbeat 10 s); the player takes a `Hold` from the
room, asks before acting and leaves notes the room reports. Where it differs:
- Not on a desktop: re-entering a room after a reload, the system share sheet, the PWA's
  update-after-leaving note. "Mời bạn bè" copies `{server}/rooms/CODE`.
- The socket sends the session as a Bearer header, not in the address (which closes one of
  `api-contract.md`'s known weaknesses for this client); the client tells the room its picture
  as a server path and shows only the server's own pictures.
- A track the room asked for is checked once when first heard (0.4 s), and a follower is looked
  at every 2 s and when the window comes back to the front, beyond the web's checks.
- A failed lobby refresh keeps the list; a wrapped centred chat line is left-aligned (Rune has
  no text alignment); the narrow chat tab centres the chat rather than scrolling to it.
- Not checked: audio by ear and a real window, avatar pictures, the room page in a light
  scheme, 1920 wide.

Downloads, playlist import and the library's export and import (built 2026-12-11,
`src/downloads.rs`, `src/downloads/`, `src/audio/local.rs`, `src/importing.rs`,
`src/importing/`, `src/library/transfer.rs`, `src/views/downloads.rs`, `src/views/import.rs`):
whole files fetched two at a time into `%LOCALAPPDATA%\Musify\downloads\` (`<id>.m4a`, an
`index.json` in the web's row shape, the lyrics; written as `.part` and renamed when whole,
leftovers swept at launch), played and seeked from disk with no connection or account; the
track menu's three states, the row mark, the "Đã tải" tab, "Tải tất cả", the "Đã tải về"
filter, the account page's count and offline note, the maintenance banner's line; "Nhập
playlist" (link, pasted list, CSV) with the web's matching; "Xuất thư viện" / "Nhập thư viện"
in the web's exact file format (a file moves both ways). Where they differ:
- Downloads ask for `fmt=m4a` (the client plays only AAC in MP4); the web's `mp4.ts` is an
  iOS fix and not ported. "máy còn cho phép" is the disk's free space, not a browser quota.
- A downloaded track's cover is not saved: offline, a cover never seen this session shows the
  placeholder.
- The client has no online/offline signal (`navigator.onLine`), so "Bạn đang ngoại tuyến.
  Nhạc đã tải về vẫn phát được." and "Đang ngoại tuyến. Bài này chưa được tải về máy." are not
  shown: the client says "Không kết nối được máy chủ." and the player's usual failure.
- Import: `<details>` is a chevron button; a CSV is read as UTF-8 (BOM stripped), at most
  16 MiB; matching folds Vietnamese and common Latin letters, not all of Unicode.
- Not seen on screen: the native Open and Save dialogs (scripts answer them), "Không lưu được
  nhạc ở đây", the account page's offline state with downloads.

Musify Conclude and the notices (built 2026-12-11, `src/conclude.rs`, `src/conclude/`,
`src/notices.rs`, `src/views/conclude/`, `src/views/notices/`): the deck of twelve pages with
its picker, the report and persona from the server's plays (the device's log signed out or
offline), the poster (1080×1920 through Rune's `capture_subtree`), its three doors (home
shelf, account page, the admin's "Xem trước"), the bell with its list, the notice dialog, the
page and the maintenance banner, with the web's unread rules. Where they differ:
- No Web Share: "Chia sẻ ảnh" is "Lưu ảnh" (Windows' Save dialog), plus a "Sao chép ảnh" the
  web does not have. The poster's text is at 84 % width (the web's canvas: semi-condensed);
  a month poster's list sits closer so the persona clears the footer.
- The deck has no `translateZ`: side cards scale and turn; the glass lens on the front card
  comes 0.5 s after it settles. Neighbour cards keep their text at every width. At the
  smallest window "Nghe nhiều nhất" is cut off and reached only by Tab.
- The page of notices is reached from the settings popover's "Thông báo" (the web shows that
  row only on phones, where the nav hides the bell). The maintenance banner leaves out "Nhạc
  đã tải về vẫn phát được…" until downloads exist, and is not shown over Conclude.
- Left out: the `/wrap-up` redirect and URL parameters (no address bar), `aria-live`
  announcements of the page and sr-only copies of the counting figures.
- Not checked: reduced motion on the deck, display scales other than 1, the 60 s / 5 min
  polls over time. A poster drawn headless (CPU) loses glyphs above about 96 px; the real
  window's GPU capture is right.

Settings and appearance (built 2026-12-11, `src/settings/`, `src/appearance.rs`,
`src/backdrop.rs`, `src/views/settings.rs`, `settings_menu.rs`, `backdrop_menu.rs`,
`mini_app.rs`): the Settings page, the nav's settings popover, schemes (light ones too),
accents, wallpapers (four shipped, or the listener's own picture), glass transparency, clarity
and lens, motion, the sheet's "Hiệu ứng nền" and lyric typeface, kept in
`%APPDATA%\Musify\settings.json` and `player.json` (volume, mute, shuffle, repeat) and synced
as the web's `settings` document. Where it differs:
- Left off the page until their parts exist: the sleep timer's row, "Khi hết hàng chờ"
  (no autoplay), install, the glass lab.
- A scheme change lands at once, without the web's circular reveal; the "Hệ thống" card splits
  dark and light straight down, not on a slant; text on glass does not flip with what is
  behind it (`contrast.ts`); blurs wider than 3 px use a 5×5 tap grid.
- The listener's own wallpaper reads JPG, PNG and WebP (the web also GIF and AVIF); with the
  lens off the note says "Kính hiển thị dạng mờ, không khúc xạ." (the web's blames the
  browser). The lyric font button sits beside the tabs, clear of the caption buttons.
- Exe +3.1 MB: three more fonts (0.37 MB) and the four wallpapers (0.74 MB). The web's glass lab is a tool, not ported.

The admin page ("Quản trị", built 2026-12-11, `src/admin.rs`, `src/admin/`, `src/views/admin/`,
reached from the settings popover's "Quản trị" by admins only, as on the web) has all six of the web's sections; where it
differs:
- A `<select>` is a glass list under its field (Rune has no native select).
- "Gửi thông báo" and a notice's "Lưu" stay disabled until title and content are filled (the
  web leaves them enabled and the browser's `required` blocks the send); editing an account
  checks the e-mail on submit with the create form's words.
- No silent retry after a failed load (the error notice's "Thử lại" does it); the sign-in rule
  switch shows the server's value again after a failed save; the notice text area has no
  focus fill; the phone layouts (cards in place of the overview table) are not built.
- Not seen on screen: the error state, dialogs' error and busy states, "Đang …" labels.

The account page ("Tài khoản", built 2026-12-11, `src/account.rs`, `src/views/account.rs`) is
ported; where it differs from the web:
- **Reached from the nav's account button:** signed out it opens the page (the web reaches it
  from the settings popover's "Đăng nhập hoặc đăng ký"); signed in its menu leads there, and
  the button shows the account's picture, which the web's nav does not.
- **Profile pictures** are read as JPEG, PNG or WebP (the web takes whatever the browser
  decodes, GIF, AVIF and BMP too) and sent as JPEG, or PNG when the picture has see-through
  parts (the web sends WebP). The Open dialog is Windows' own (`native-file-dialog`).
- **Not seen in a real window:** the native Open dialog (headless runs answer it from the
  script) and the "Đang ngoại tuyến" state (a headless run keeps no session to find
  unreachable).

Home (with its library-fed sections), mix, charts, search, artist, playlist, album and genre
pages are ported; where they still differ:

- **Home:** the week strip and the Conclude shelf read this computer's play log, which starts empty: plays
  counted before 2026-12-11 are only in the counts, as a new browser's log starts empty on
  the web. "Làm mới" keeps its count when the listener leaves the page and comes back (the
  web starts again at its first mix, from its query cache), and a failed "Làm mới" leaves the
  shelf as it was.
- **The mix page:** "Phát" and "Trộn bài" switch the player's shuffle off and on as the web's
  do.
- **The track menu** has the web's entries.
- **"Trộn bài"** plays a shuffled copy of the list: the player has no shuffle mode to switch on
  as the web's collection page does.
- **Glass:** the mood and genre tiles on the search page are dark panes with a top-lit rim,
  their light cut off at the tile's corners and softened by extra gradient stops, not glass
  (the home page's are glass), since each pane of glass copies the frame; the search field
  uses the default optics (the web asks for a smaller bezel there).
- **Shelves** scroll sideways with Shift and the wheel or a trackpad, without snapping.
- **Type:** the two web fonts are subset to Latin and Vietnamese; text in another script (a
  Korean or Japanese title) falls back to Windows' fonts, as a browser without them would.

The library is ported. "Phát tất cả" is tinted
glass in the artwork's accent, as the web's. A playlist open in the library closes with the
titlebar's back, as the browser's back does on the web; a playlist page has a back button the
web leaves to the browser.

In the Now Playing sheet (built 2026-12-10, `src/views/now_playing.rs`):
- **The equalizer** (built 2026-12-11, `src/equalizer.rs`, `src/views/equalizer.rs`) opens
  from the sheet and from Settings ("Mở bộ chỉnh âm"). Where it differs from the web: the faders' tracks and knobs are drawn (a dark well, a
  light knob with a lit rim), not glass, since each pane of glass copies the frame and twenty
  would be too many at once; the dialog itself is glass. The curve's fill fades in twelve
  steps rather than a smooth gradient. A curve can never clip: when the bands (with the
  preamp) would lift any frequency above full scale, the client lowers the preamp by the rest
  (`safe_preamp`), and the curve is drawn with that, so raising "Tiền khuếch đại" on a flat
  curve changes nothing; the web lets the listener clip. Settings are kept in
  `%APPDATA%\Musify\equalizer.json` (the web's `musify.equalizer.v1`), per computer, not synced.
- **Playback** (rebuilt 2026-12-11, `src/audio/`) plays only AAC-LC.
  - That is what the server serves for `?fmt=m4a` whenever YouTube has it: itag 140, or as a last
    resort the 360p video file (itag 18), which plays since 2026-12-12.
  - A track whose only MP4 stream is HE-AAC says "Không tải được bài này". The web plays it. A file without a `sidx` seeks by
  reading fragment headers forward, slower than the web over a slow line.
- The queue does not extend itself with similar tracks at its end (autoplay), so an empty
  queue says only "Hết hàng chờ."
- The phone layout (one scrolling column) and the drag handle that pulls the sheet down: the
  window always uses the web's wide layout and closes with the button or Escape.

Desktop work remaining here includes a tray icon.

## Missing compared with Aurora

Behaviour the original app had that is not here yet. Enough detail to rebuild each.

- **Player:** crossfade, a shared-element morph from the dock into the full-screen
  player.
- **Wrap-Up's all-time view** ("Toàn hành trình"): Conclude is a month or a year now,
  as asked. The server still writes all-time summaries if `/admin/conclude/send` is
  given `year: "all"`; the admin page no longer offers it. The admin preview is a
  year only, from the server's summary, so it lacks the opener, discoveries,
  sessions and weekdays that a listener's own Conclude has.
- **Mobile audio:** Aurora's Android background-playback fixes. (The iOS MP4 header
  fix is done, on the server and for saved copies.)
- **Accounts:** Supabase sign-in and its device envelope for native shells, the
  activity heartbeat, the first-run admin bootstrap screen (`ADMIN_PASSWORD`
  replaces it), changing your own e-mail address (an admin can).
- **Admin:** the live activity tab (needs the heartbeat), the electricity price and
  energy figures (Linux-only data), the Supabase backfill button, the diagnostics
  page, the network and Node heap figures in server health (event-loop lag is now
  scheduler lag).
- **Maintenance:** the `[[maintenance:lock]]` variant put listeners into an
  offline-only mode; it now shows the same banner as a plain maintenance notice. No
  full-page view when the server cannot be reached.
- **Announcements:** system notifications on the device for new notices.
- **Conclude:** Aurora's admin-only 3D presentation and its demo mode; the "top N%
  fan" figure.
- **Playlist import:** Spotify's Web API for playlists past 100 tracks; importing
  into an existing playlist.
- **Downloads:** choosing a lower quality (the server supports `q=low`).
- **Listen Together:** "play this list in the room now" (replace the shared queue);
  a sound and a system notification for mentions.
- **Search:** advanced filters and suggestions as you type.
- **Install:** an install prompt and the iOS "add to home screen" guide; the
  Android app and its over-the-air updates; the Electron desktop app.
- **Stream path extras** dropped with the Express code: proxying audio from another
  server, the ffmpeg "faststart" remux, a warm yt-dlp worker, stream figures in the
  admin diagnostics.

## Milestone 13 (owner's batch of 2026-11-29): done and deployed

Asked before the accounts deploy: the push and the Railway variables waited for it.
Details are in the log.

Refinements:

- [x] Now Playing cover reaches the column's width on large screens (it was capped at
      40dvh); container query on `lg`.
- [x] The mute button keeps its circle (`shrink-0`).
- [x] Shelf covers are not clipped at the top when they grow on hover.
- [x] "Tiếp theo" becomes "Hàng chờ": what played, what is playing, what is next.
- [x] Text on glass follows what is behind it (dark or light), not only the scheme:
      `glass/contrast.ts` samples known backdrops (canvas, aurora, wallpaper, artwork).
- [x] Sleep timer as a timer: a scroll wheel of minutes, presets, a countdown.

Features:

- [x] Listening needs an account by default: server setting (admin can turn it off),
      enforced on `/api/stream` and `/api/resolve`; the web app asks to sign in.
- [x] Volume: default 60 % on a squared curve (was 100 % linear); stored levels reset once.
- [x] Equalizer: 10 bands, preamp, presets, response curve, glass sliders; in the
      player and in Settings. Web Audio graph made only when needed (iOS background).
      Kept per device, not synced (it depends on the headphones). Dialog backdrop blur
      lowered from 6 px to 2 px at the owner's request.
- [x] Breathing backgrounds everywhere, a livelier Now Playing background with styles,
      speed and strength; an in-app "reduce motion" setting.
- [x] Home: generated mixes, YouTube Music moods and genres (glass tiles), a stats
      strip. Playlist and album pages. Search: filters (songs, artists, playlists,
      albums) and suggestions. Charts: top, trending, artists, playlists, more countries.
- [x] Library: grid, list and detailed views; sort by date added, title, artist, last
      played, play count, length; filter by text and "downloaded"; per list, remembered.
- [x] Chill mode replaced by "Chế độ thư giãn": a widget grid (clock with world time
      zones and the lunar date, waveform, player, artwork, lyrics, queue, calendar,
      notes, focus timer, breathing guide, today's listening), laid out per screen
      shape, edited by dragging, presets.
- [x] Wrap-Up becomes Musify Conclude, monthly and yearly, from the server's plays
      when signed in: a horizontal deck (swipe, wheel, keys), 3D, glass, interactive.

## Next up

1. Verify the new audio fallback on
   Railway. Check the alternate-file log lines in `DEPLOY.md` and confirm that
   a signed-in player resumes and plays to the end. The outgoing address check
   is complete (`issued_apart` was false on all 69 refusals from 12-13 to 12-19).
2. Make yt-dlp's time limit a setting and give the quick start more room on slow
   hosts (at 0.1 CPU yt-dlp needs about 60 s against a fixed 25 s), so a free
   0.1-CPU host becomes an option again.
3. Rooms to Rust, then delete Express and the second process in the container.
4. The listener's own statistics (Tài khoản, Thư viện) from the server's plays, as
   Conclude already is, so they cover every device.
5. Import into an existing playlist; a quality setting; crossfade.
6. A WebGL lens so Safari and iOS get refraction on the Now Playing sheet.
7. Android and desktop shells on `apps/web`.
8. Web and Windows players — add “Âm lượng cân bằng” to the “Bộ chỉnh âm”
   dialog so listeners can toggle it without leaving the player. Keep the
   control in Settings and have both controls reflect the same preference.
9. Web and Windows players — replace the “Hiệu ứng nền” icon with one that
   fits the surrounding player controls. Make the background effects visibly
   distinct so switching between them on the same song makes a clear difference.

## Not verified yet

- A real automatic upgrade from Windows 0.3.0 to its successor. The normal exit
  and explicit restart paths were exercised with a stand-in installer.

- Safari, Firefox and a real phone. iOS above all: the MP4 header fix, background
  audio, sharing the Conclude poster, dragging the queue and relax-mode widgets by
  touch, the equalizer's audio graph with the screen locked, the web app opened with
  no network (signed-in state kept, downloads playing).
- Two real browsers with audio in one room (the second member was always scripted).
- A 1000-track import against the rate limit; Spotify short links.
- Accounts on the live deployment: the cookie between Pages and Railway, sending
  reset codes over real SMTP (only
  the log mailer was used), two real devices syncing one account (the second was
  scripted).
- The reveal animation by eye (headless screenshots show the end state).
- The Windows client's own playback (2026-12-11) on a slow or dropping network, an HE-AAC
  track, and its equalizer by ear.
- Known and unfixed: a pause the system forces (a call, another app taking the
  audio) leaves the player showing "playing", because the store only believes pauses
  it asked for.

## Log

Newest last. One entry per milestone or owner request.

- 2026-11-27 — Forked from Aurora, reviewed, plan approved. New web app in
  `apps/web` with the glass engine refracting in Chromium; the app shell and charts.
- 2026-11-27 — Rust server as the front door; agent docs and skills.
- 2026-11-27 — Milestone 1, core listening: home, search, charts, artist, library,
  player, lyrics, queue, shortcuts.
- 2026-11-27 — Milestone 2: lyrics in Rust, installable app, local accounts.
- 2026-11-27 — Milestone 3: charts in Rust (rustypipe), themes, settings, sleep timer,
  autoplay, session restore, library export.
- 2026-11-28 — Milestone 4: search, artists and radio in Rust.
- 2026-11-28 — Milestone 5: Listen Together.
- 2026-11-28 — Milestone 6: offline downloads.
- 2026-11-28 — Milestone 7: room suggestions with notes, mentions, queue reordering.
- 2026-11-28 — Milestone 8: clearer glass with a clarity slider, full-width desktop
  layout, profile pictures, play statistics.
- 2026-11-28 — Milestone 9: the stream path in Rust, first audio in 0.4 s.
- 2026-11-28 — Owner's glass defaults and a rebuilt Glass Lab.
- 2026-11-28 — Milestone 10: personalised suggestions and playlist import in Rust.
- 2026-11-28 — Milestone 11: admin area, announcements, Wrap-Up.
- 2026-11-28 — Accents that show, wallpapers, six schemes, previews in Settings.
- 2026-11-28 — Chill mode.
- 2026-11-28 — **Public release as Musify.** The project is renamed from Aurora to
  Musify everywhere (the aurora lighting keeps its name), and published as
  `huuunleashed/Musify` from a fresh history, with credit to Aurora. Removed: the
  legacy `frontend/` and `desktop/` trees, Aurora's deployment files, workflows and
  environment values, stale guides and screenshots. Added: cross-site deployment
  (`VITE_SERVER_ORIGIN`, `VITE_BASE`, cookies and CORS for it, trusted proxies), a
  Docker image for a Hugging Face Space, workflows for checks, Pages and the Space,
  Express tests in `npm run check`, and new docs (`README.md`, `AGENTS.md`,
  `ARCHITECTURE.md`, `DEPLOY.md`, this file), README screenshots, and a Musify app
  icon in place of Aurora's logo. Local data under the old `aurora.*` names is
  carried over on first load (`lib/formerNames.ts`, `app/carryOver.ts`), and library
  files exported as Aurora still import.
  - Verified: `npm run check` (293 web, 6 Express, 167 Rust tests); smoke test
    25/25; the carry-over in a fresh headless Chrome with seeded old databases
    (rows, indexes, audio blobs, settings, old databases removed); the Pages build
    served under `/Musify/` from another origin (data, deep links, sign-in restored
    from the cookie after a reload, playback, service worker active); the Docker
    image built and run locally (health, charts, the app, CORS for the Pages
    origin, audio, user 1000).
  - Not verified: the real GitHub Pages and Hugging Face deployments (waiting on
    the owner's Hugging Face account), a truly cross-site cookie (local origins are
    all one site), the proxy hop count on Hugging Face.
- 2026-11-28 — **Server on Railway, not Hugging Face.** Hugging Face now charges for
  Docker Spaces. Render's and Koyeb's free tiers were measured with the image at
  their limits (0.1 CPU, 512 MB): memory fits (380 MB peak), but yt-dlp needs about
  60 s against the server's 25 s, so songs stop after their first minute. The owner
  chose Railway (Hobby plan, a small overage accepted). `deploy/start.sh` now takes
  the host's `PORT` for the Rust server and keeps Express on a private 4001; the
  Space workflow and README are gone. Railway: project `musify`, Singapore, one
  replica, sleeps when idle, health check `/api/health`, a volume at `/data`,
  `RAILWAY_RUN_UID=0`, deploys from `main` on server paths. Pages now builds with
  `SERVER_ORIGIN` set to the Railway address.
  - Verified live: health, charts, search, the app and its deep links at the
    Railway address, CORS with credentials for the Pages origin, the Pages build
    carrying the server address.
  - **Audio does not work on Railway**: YouTube answers both the quick start and
    yt-dlp with "Sign in to confirm you're not a bot" (an IP block).
  - `ADMIN_PASSWORD` is the owner's to set; until then the admin cannot sign in.
- 2026-11-28 — **Cloudflare WARP in the container** (owner approved), to get past
  YouTube's block. `MUSIFY_WARP=1` makes `deploy/start.sh` register an anonymous
  WARP device with `wgcf` (kept in `/data/warp`), run it with `wireproxy` as a local
  HTTP proxy, prove it with a real request, and hand `HTTPS_PROXY`/`YTDLP_PROXY`
  to the Rust server (reqwest and rustypipe honour system proxies); otherwise it
  goes out directly. Tools pinned by version and checksum. Also: yt-dlp now asks
  as the visionOS client (`YTDLP_PLAYER_CLIENTS=visionos` in the image). With Deno
  installed it chose the TV client, whose addresses refused about half of all
  ranged requests past the start of a file, so the whole-file continuation failed
  at random; visionOS addresses served 4 of 4.
  - Verified locally (Docker): WARP up (`warp=on`, Singapore), whole songs in
    4–7 s with no refusals, the registration reused across restarts.
  - **Does not work from Railway**: Cloudflare answers the handshake, then no data
    comes back (packet sizes 1100/1200/1280, ports 2408/4500; the first try
    passed a tiny request and stalled on real ones). Turned off on the service;
    live audio is still blocked. The owner decides the next way around it.
  - Railway had no deployment trigger: setting the repository through a config
    patch does not create one, and creating one needs Railway's GitHub app to see
    the repository. Deploys go through `railway redeploy --from-source` until the
    owner grants that access.
- 2026-11-29 — **YouTube cookies from a Railway variable.** `YTDLP_COOKIES_TXT` holds
  a `cookies.txt` from a throwaway account; the start script writes it to the
  volume when it changes and lets yt-dlp choose clients that send cookies. Waiting
  on the owner to set it.
- 2026-11-29 — **Milestone 12: accounts and the database in Rust.** SQLite store with
  migrations; sessions as rows with day-long signed tokens and a 180-day device
  cookie; the owner as a real account; Argon2id with Express's scrypt hashes
  carried over; registration and approval, password reset by e-mail code (SMTP, or
  `MUSIFY_MAIL=log` locally), play statistics, announcements, Wrap-Up (in Vietnam
  time), avatars with versioned caching, admin users and requests, server health
  from `sysinfo` with rooms figures from Express, a one-time import of Express's
  store. Express now serves rooms only, trusting the identity Rust passes.
  Self-service in the web app: rename, change password, the devices signed in (end
  one or all others), delete the account, forgot password. Library and settings
  sync with a three-way merge. Admin pages updated (owner row, refresh instead of
  sync, scheduler lag). Removed: Express's account, admin, avatar, reset and health
  code, Supabase, `nodemailer`.
  - Verified: `npm run check` (306 web, 227 Rust, 5 Express tests); smoke test 37/37;
    in the browser: sign-in, rename, ending another device, a favourite and a
    setting syncing, a concurrent edit from a scripted second device merged, the
    session restored from the cookie after a reload, password reset with the logged
    code, another account replacing the device's library, the admin tabs, deleting
    the account, the mobile layout. The Docker image with a volume seeded with an
    Express store: the import (account, plays, notice, picture), the imported
    listener signing in with their Express password, the smoke test 37/37, sessions
    surviving a restart, the import running once.
  - Found on the way: the image had no `MUSIFY_DB_PATH`, so the database would
    have lived in the build folder and been lost on every deploy (now
    `/data/musify.db`); a Windows checkout gave `deploy/start.sh` CRLF endings,
    which broke local image builds (the image now strips them).
  - Everyone signs in again once after this deploys (Express sessions are not
    carried over). The owner must set `ADMIN_PASSWORD` on Railway.
- 2026-11-29 — **Milestone 13: the owner's batch.** Refinements: the Now Playing cover
  fills its column on large screens; the mute button stays round; shelf covers no
  longer clip on hover; "Hàng chờ" shows what played, what plays and what is next;
  text on glass follows the lightness behind it; the sleep timer is a wheel with
  presets. Features: listening needs an account by default (an admin setting;
  `/stream` and `/resolve` take the session as `?t=`); a quieter default volume on a
  squared curve; a 10-band Liquid Glass equalizer in the player and Settings;
  breathing backgrounds and a livelier, configurable player backdrop, with an in-app
  "less motion"; home mixes, moods and genres, stats, playlist and album pages,
  search filters and suggestions, richer charts (`browse.rs`); library grid, list and
  detail views with sorting and filters; relax mode replacing Chill mode; Musify
  Conclude replacing Wrap-Up, with `/me/plays` on the server. Mid-way requests from
  the owner: a lighter dialog blur, a readable "ĐANG PHÁT", glass mood tiles, and a
  laggy hover on Conclude's card (the tilt is gone, side cards are flat, the lights
  are gradients; measured at 60 fps idle and under the pointer).
  - Verified: `npm run check` (351 web, 234 Rust, Express tests); smoke test 39/39
    (adds the listening rule and `/me/plays`); in the browser at 1440×900 and phone
    size: sign-in prompt, cover, queue, timer, equalizer, backdrops, glass mood tiles,
    library views, relax mode (presets, drag, resize, remove, add, phone layout,
    waveform and lyrics while playing), Conclude (month and year, keys, wheel, slides).
  - Not verified: touch dragging on a real phone, Safari, the poster on iOS.
- 2026-11-29 — **Milestones 12 and 13 deployed.** Pushed `3eac1fd`; checks and Pages
  passed, Railway built it. On Railway: `ADMIN_PASSWORD` and `YTDLP_COOKIES_TXT` set
  (cookies from a youtube.com-only export; the file was deleted from the PC),
  `ADMIN_SESSION_SECRET` removed (nothing reads it). The live server started with a
  new database (migration 1), "YouTube cookies: in use", and found no Express store
  under `/data/accounts`, so no old accounts were carried over: only the owner
  exists. A second, detached volume (`musify-volume`, 4 MB) is due for deletion on
  2026-11-30 20:45; if it held the old Express store, it must be attached and the
  import run before then. Checked live: health, `/auth/options` (sign-in required to
  listen, no SMTP so no reset codes), Vietnamese mood names, `/stream` and
  `/me/plays` refusing without a session, the Pages site. Not checked live: signing
  in and a whole song playing (needs the owner's password).
- 2026-11-29 — **Live songs stopped at about 38 s.** The owner's first play: the
  quick opening played, then the whole-file download failed four times ("audio
  download failed", the generic CDN message). Checked inside the container
  (`railway ssh`, a key `railway-musify` registered for it): with cookies yt-dlp
  switches to `tv_samsung`/`web_embedded`/`web`; `tv_samsung`'s address was refused
  by the CDN at 80 % of the file (403), the others gave none; `visionos` with the
  same cookies was served to the end (206). `deploy/start.sh` used to drop
  `visionos` when cookies were set. Fixed live with `YTDLP_COOKIE_CLIENTS=visionos`
  on Railway (the running server confirmed); in the repo `start.sh` now keeps
  `visionos` by default and the CDN refusal is logged as a warning. Not pushed yet.
- 2026-11-29 — **Relax-mode variants, a Siri-like wave, offline sessions.** The
  owner found the waveform "like an ECG", then the first redesign unimpressive, then
  the real-waveform one jerky; it is now drawn as Siri draws (`wave.ts`), with a
  silk-strand style (Siri's older look) and a glowing orb. New variants for the
  clock (`clockWords.ts` says the time in Vietnamese), the player and the lyrics'
  typeface (`player/lyricFont.ts`; Lora, Nunito, Dancing Script added). The stacked
  clock's gradient minutes were cut on the right (painted with the background);
  fixed with padding. Opening the app offline no longer signs out (see Decisions).
  - Verified: `npm run check` (362 web, 234 Rust); in the browser while playing:
    every wave style (frame rate unchanged at the pane's 30 fps), every clock face
    and player look, lyric faces in the player and in relax mode; the server
    stopped, a reload shows "Đang ngoại tuyến" and keeps the session; the server
    back, the session returns without a reload.
  - Not verified: a downloaded track playing with the network off (no download on
    the test account), the iPhone web app itself.
- 2026-11-29 — **Conclude on phones** (owner: "not right yet"). At 375×812 the cards
  were shorter than the room left (200 px kept for a player that may not be there),
  so pages were cut: the opener lost its last song, the artist page the top of the
  photo, the rhythm page its dial and last line. The cards beside the front one
  showed slivers of their text, the count "10 / 11" broke over two lines, and the
  hint spoke of a mouse and keys. Now, on phones: the deck keeps room for the tab
  bar, and for the player only when it is shown (`:has(.player-dock)`); the dots are
  hidden (the count says where you are); side cards show only their edge; pictures
  and the dial size to the card's height when stacked; pages centre "safely" and
  scroll inside the card if they are still too tall; the hint says to swipe. The
  desktop deck is unchanged.
  - Verified in the browser at 375×812 with the player shown: all eleven pages of a
    month; the desktop deck after it.
- 2026-11-29 — **Live: "YouTube đang từ chối máy chủ này"** for a friend of the owner,
  about an hour after the cookie fix. In the container every client, with and
  without the cookies, got "Sign in to confirm you're not a bot": YouTube is
  checking Railway's address again. The cookies do not help because they are not a
  signed-in session: no `SID`, `__Secure-1PSID` or `LOGIN_INFO`, and youtube.com
  answers `LOGGED_IN: false` with them. They worked earlier only because visionOS
  needs no sign-in while the address is trusted. Needs a new export, signed in
  (DEPLOY.md). Meanwhile: yt-dlp's own error now reaches the log at warn (addresses
  left out; it was debug only), and the start script says when the cookies are not
  a signed-in session.
- 2026-11-29 — **Live audio back, with a signed-in session and PO tokens.** The owner
  exported the cookies again while signed in (`SID`, `__Secure-1PSID`,
  `LOGIN_INFO`; uploaded, the local copy deleted). That got past the bot check,
  but then yt-dlp skipped `visionos` (it takes no cookies) and every other client
  failed: web ones SABR-only, `tv_samsung` refused past a minute. The image now
  builds bgutil 2.0.2 (the PO token provider; source and plugin pinned by
  checksum) and `start.sh` runs it on the loopback; with tokens `web_music` and
  `web_creator` were served to the end on Railway, so they are the default with
  cookies (`YTDLP_COOKIE_CLIENTS` set to the same on the service). CI also caught
  a Rust formatting slip that `npm run check` did not look for; it does now.
  Railway still has no deploy trigger: deploys were `railway redeploy --from-source`.
- 2026-11-29 — **Owner's iPhone report on Xếp hạng.** The region switch looked half
  lit once scrolled to "Nhật Bản": the glass element was itself the scroll
  container, so its rim light (`::before`) scrolled away with the buttons. Fixed
  there, in relax mode's toolbar and in dialogs (long ones scroll inside the glass
  now); the rule is in the liquid-glass skill. The chart's leader cover fills the
  column on phones instead of sitting at 18 rem on the left. The blur at the top of
  the screen is iOS's own edge effect under the status bar; the owner chose a soft
  fade over a solid status bar, so on phones the page now fades into a band of
  the canvas before it reaches the clock (`.top-fade`), and pages start below it.
  - Verified at 375×812: the switch scrolled to the end, lit across; the sign-in
    dialog; the top fade with a 59 px inset imitated (Chrome has no notch); typecheck,
    lint, web tests. Not verified: on a real iPhone.
- 2026-11-29 — **Music on with the iPhone app left, and plays first on a busy
  server.** The owner asked for the best route to background audio on iOS (they
  pointed at the Audio Session API) and for several speed-ups at once.
  - iOS: the player claims `navigator.audioSession.type = 'playback'` (iOS 17+),
    so WebKit treats the page as a music player. Visuals no longer route the
    player through Web Audio on iPhone and iPad (`lib/device.ts`): iOS stops an
    AudioContext with the screen locked, and an element routed into one is heard
    only through it. The relax waveform and the "Theo nhịp" backdrop read
    `requestSpectrum()`, the real analyser elsewhere, an imitation there
    (`player/spectrum.ts`: a beat, phrases, off-beat ticks; it does not follow the
    song, and both controls say so). The equalizer still needs the graph; on Apple
    devices its note says it stops background music until Musify is reopened. The
    next downloaded track is opened ahead, so the change of track has no silent
    gap (the moment iOS takes the audio back). The lock screen gets the position
    (`setPositionState`), and its play and pause no longer toggle blindly.
  - Server: plays before work ahead (`stream/priority.rs`): yt-dlp has
    `YTDLP_CONCURRENCY` slots (default 4, was 2), the next track and downloads
    (`/resolve`, `/stream?ahead=1`) may hold half, and a track fetched ahead that
    someone plays moves up at once. When InnerTube refuses the server (as on
    Railway), the quick lookup is skipped for ten minutes instead of costing every
    play a refused request first. A request for any container is served from the
    AAC copy made for an Apple device. The image uses yt-dlp's unpacked build
    (0.38 s to start against 0.75 s, measured in Docker), and keeps 3000 MB of
    audio (was 1024). Every lookup and open logs its time at info.
  - Client: the next track is fetched once the current one has played 10 s (was 30
    s before its end), so the server has minutes to get it ready.
  - Verified locally: `npm run check` (369 web, 242 Rust tests); five tracks
    fetched ahead and one played at once: the play's lookup started at once while
    three ahead waited 4–7.6 s; a track waiting ahead that was then played was
    moved up and looked up with no wait. In Chrome posing as an iPhone (user agent
    and touch): playback, the media session reporting "playing", relax mode's wave
    drawn and moving, and no AudioContext made; on desktop the wave still makes
    one and reads the music. The unpacked yt-dlp with the bgutil plugin in Docker.
  - Verified live (deployment 13beb3b3): 4 yt-dlp slots, cookies and bgutil in use,
    yt-dlp's unpacked build starting in 0.46–0.51 s (was 0.75–0.85) with the
    plugin loaded; two songs resolved in 4.4 and 5.2 s and served at 90 % of the
    file. CI and Pages green.
  - Not verified: on a real iPhone (lock screen, app switch, a track change in the
    background, downloads); the speed-up on Railway under load; whether InnerTube
    refuses Railway now (the log says so on the first play).
- 2026-12-03 — **Maintenance: songs stopping after 40 seconds.** The owner asked
  for a read of the last days' logs. Four days (29/11–03/12), 698 server lines and
  2460 requests:
  - **Audio:** from 2 Dec 17:45 every song stopped at the end of its quick opening:
    the CDN refused the yt-dlp address at the join (403), four lookups in a row,
    then the download failed; 24 of the last 24 tracks, in two bursts (17:45–17:52
    on 2 Dec, 07:31–07:33 on 3 Dec), all for browsers that take Opus. The first
    failure came with a new YouTube player (21c1f4b5). An hour later, by hand in
    the container, every way worked (cookie way, `web_music` and `visionos`
    without cookies, Opus and AAC, open-ended and late ranges, with the server's
    own yt-dlp cache), so the cause could not be pinned down. The server now keeps
    three ways to ask yt-dlp and moves on from one that is refused or whose
    address the CDN cuts off (`ways`, `order`, `AudioResolver::refused`), instead
    of retrying the same way four times. `visionos` without cookies is first: no
    token, 1.7 s against 3 s.
  - **Cookies:** the session ended within an hour of the last deploy (29/11 16:54
    on): yt-dlp wrote the signed-out cookies back and `web_creator` now answers
    LOGIN_REQUIRED. The cookie way is now the last resort; re-export only if the
    others are refused.
  - **Fine:** no 5xx; 499s are searches the app cancelled; yt-dlp lookups 2.4–3.5 s
    (p50 3.0); quick starts 150 ms (p50); InnerTube refused the server once (12-02
    16:40, paused 10 minutes as designed); plays waited for a slot only behind the
    failing retries (p90 2.3 s). The container slept and woke 19 times; the first
    request after a wake takes 1–2 s.
  - Start lines that are not warnings go to stdout, so Railway no longer shows them
    as errors. DEPLOY.md has a "Reading the logs" section for the next pass.
  - Verified live (deployment 628e7d16): the server lists its ways (visionos;
    web_music; web_music,web_creator with cookies); three songs that failed on 3 Dec,
    asked the first way exactly as the server asks, resolved in 1.4–4 s and were
    served from the join and at 90 %. Not verified: a failover happening in
    production (it needs YouTube to refuse a way); the log will show "yt-dlp way set
    aside" when it does.
- 2026-12-05 — **Songs stopping after a few seconds; mixes remade on play.** The
  owner's report, both fixed.
  - **Audio:** when YouTube bot-checked `visionos` (3 Dec 10:11, 5 Dec 09:19), the
    failover went to `web_music` without cookies, whose PO token could not be made
    (bgutil got no BotGuard challenge), so it offered only format 18, a 360p video.
    The server took that as the last resort, the join with the Opus opening was
    refused as a different file ("Nguồn âm thanh đổi giữa chừng"), and the song
    stopped; the player picked it up again a few seconds later from the whole file,
    or the listener skipped. 9 of 9 such tracks. Now an answer must fit (audio
    only, the encoding the opening began) or the next way is asked, and a way that
    offers only video is set aside. The cookie way, though signed out, had every
    audio format. Lookups log the encoding asked for and given.
  - **Mixes:** the mix page fetched "Mix khám phá" under a key holding the taste
    signature, which a play changes (its top seeds are the latest tracks), so
    playing from the mix fetched a new one. A mix is now made once a day and kept
    on the device (`mixMemory.ts`); the page also keeps the card it opened with, so
    local mixes do not reorder under the listener. Home's "Gợi ý cho bạn" had the
    same fault: it keeps the taste it opened with until "Làm mới".
  - Verified: `npm run check` (372 web, 247 Rust tests). In the dev app: the mix
    page with three plays recorded kept the same 24 tracks and asked the server
    nothing; after a reload the same mix came from the device; Home's shelf kept
    its 20 tracks through plays, and "Làm mới" still fetched a new set. In the
    container: `visionos` bot-checked, `web_music` without cookies down to format
    18, the cookie way offering 251 and 140. Not verified: a failover that skips
    a video answer in production.
- 2026-12-10 — **Windows client prototype** (`apps/desktop`). The owner asked whether a light
  native Windows client with full Liquid Glass could be built on Rune (Anomaly's GPU-drawn Rust
  UI framework), then for a prototype in its own folder, kept close to the web app, with
  sub-agents for the rest. Built: the web app's shell (aurora, nav capsule in a titlebar the
  app draws, the dock), refracting glass, the home chart, search,
  sign-in with the session kept in Credential Manager, playback through Rune's range reader,
  artwork decoded at its drawn size. The owner found the first glass (a rune-fx lens) unlike
  the web's; it was replaced by a port of the web engine itself.
  - Verified: in a real window against the local server, a chart track played (Media
    Foundation and WASAPI; the position ran 0–15 s in the log), the session came back on the
    next launch by itself; headless snapshots of the shell, the glass dialog refracting the
    covers behind it, sign-in with a QA account. Debug build: 207 MB private memory on an RTX
    laptop while playing (D3D12 on that GPU takes about 60 MB of it), about 4 % of one core.
  - Found: Rune cannot send request headers to Media Foundation on Windows, Media Foundation
    did not play the fragmented MP4 by URL, and Rune's audio position needs a stated length
    (see Decisions). YouTube's image CDN sometimes leaves a request hanging; images get a 10 s
    limit and one retry. The owner heard music while the first build's clock stood at 0:00:
    Rune gives a Windows audio clip no position without a stated length; the client's own
    clock fixed it (seen running in the log).
  - Release build (thin LTO): a 36.6 MB exe; against the local server, 180 MB private memory
    at rest with the home page loaded (D3D12 takes a good part of it), 0.15 % of one core at
    rest (the window draws no frames when nothing moves).
  - Not verified: sound by ear, a long session, memory while playing in the release build.

- 2026-12-10 — **Windows client: home page and charts page** (`apps/desktop`). The home page
  replaced the chart-only prototype with the web app's page in its order: greeting, week
  stats strip, recently played, Conclude shelf, generated mixes, personalised suggestions,
  "because you listened", mood tiles, trending in Vietnam, new releases, and the global /
  US-UK / Korea shelves. The charts page (nav: Xếp hạng) has the region switch, the leader
  with play/shuffle, Top 30/50/100, the diacritic-insensitive in-chart filter, ranked rows,
  and YouTube Music by country (trending, top artists, top songs, genre charts) plus mood and
  genre tiles. Library-fed sections read `browse::taste`, empty until the library port lands,
  so they stay hidden as they are on the web with no history; mixes/week/filter/country logic
  is ported with tests. Verified headless against the local server at 1280x820 and 920x620:
  home shelves and mood tiles, region switching (Việt Nam -> Hàn Quốc), filtering ("son tung"
  found Sơn Tùng at rank 3), and the country picker (Việt Nam -> Hoa Kỳ). Not verified: a
  signed-in greeting and playback from the new shelves (headless runs make no sound), and
  the taste-fed sections, which need the library. The server's new-releases and overview
  top/trending answers were empty/failing, so those shelves hid, as on the web.

- 2026-12-10 — **Windows client: search, artist, playlist, album and genre pages, and going
  back** (sub-agent, own branch). Ported from `features/search`, `features/artist`,
  `features/collection` and the `tracks` pieces they use. Search: the sticky glass field with
  YouTube Music's suggestions (arrow keys into the list), the five filters, recent searches
  kept on the computer (`%APPDATA%\Musify Desktop\recent-searches.json`, as the web keeps them
  in the browser), moods and genres before searching, then artists, playlists, albums and
  songs with "Xem thêm kết quả", the old results dimmed while a new query loads, and the web's
  loading, empty and error states. As on the web there is no top-result card (the old desktop
  page had one). Artist: two columns from 1280 pt with the left one held in view, play,
  shuffle, "Giới thiệu" with "Đọc thêm", ten songs then all, related artists. Playlist and
  album: cover (or a mosaic), eyebrow, length, play, shuffle, numbered rows for albums, other
  versions or related playlists. Genre: its sections as shelves. While nothing plays the aurora
  follows the page's artwork (`usePageArt`).
  - Navigation: routes carry their ids (`Route::Artist`, `Collection(kind, id)`, `Genre`,
    `ArtistNamed`); a history of 50 visits keeps the search query and filter so going back
    restores them; the nav's "Tìm kiếm" opens a fresh search as the web's link does. Back is
    a glass button at the titlebar's left end (the window has no browser chrome), the mouse's
    back button, Alt+Left and the Back key. Each page opens at the top, as the web's
    `ScrollToTop`. Pages stay cached (24 of each kind), so going back shows them at once.
  - Verified with headless renders against the local server at 1280×820 and 1000×760: idle
    search with moods and genres and a recent search, results for "son tung" with the
    suggestion list, the sticky field with albums and songs scrolling under it, the Album
    filter, Sơn Tùng M-TP's page (wide and narrow, "Đọc thêm", all 76 songs, related artists),
    a related artist, Alt+Left, the titlebar's back button and the mouse's back button
    restoring the search with its filter, the Sky Tour album, the "Buồn" mood page, keyboard
    picking of a suggestion, the empty, loading and error states. Compared with the web app's
    search and artist pages at 1280×820 in a browser: same sections, order, sizes and words.
  - Not verified: playing from these pages with a session (the headless runs were signed out;
    "Phát" reached the sign-in prompt with the album's tracks queued), a real window.

- 2026-12-10 — **Windows client: the library and its sync** (sub-agent, own branch). Ported
  `library/` (model, sorting, stats, the store), `sync/` (engine, merge) and the library
  page with the web's list views, playlists and history; hearts and a "more" menu (its
  library entries) on every track row. The account's library document is the web's, so both
  apps share one library.
  - Verified with the QA listener against the local server, headless with an isolated data
    folder: three favourites made signed out went into the empty account on sign-in
    (revision 1); a playlist made from a row's menu and a second song added from the picker
    (revisions 2–3); an edit written by another device mid-run (a favourite, a rename, a new
    playlist) merged three ways with a local favourite (revision 5, both sides kept, the
    web's order); signing in as the QA admin replaced the device's library with the admin's
    empty one and wrote nothing to it; signing back in as the listener brought the
    listener's back. In a real window a song entered the history when it started and reached
    the account two seconds later. Snapshots of every view: rows, covers, table, the native
    sort picker, header sort, filter, playlists, the playlist page, its menu, the delete
    confirmation, the empty states, history. 35 new unit tests (model, sorting and the
    collator, stats, merge as `merge.test.ts`, sync decisions, dates against `Intl`).
  - Not verified: a counted play reaching `/stats/play` (it needs 30 s of sound, longer than
    a test window may play), the sync on the window coming back, the flush before signing
    out (the tests must not sign out).

- 2026-12-10 — **Windows client: the Now Playing sheet** (sub-agent, branch from the
  prototype). Ported `NowPlaying.tsx` with `Scrubber`, `Lyrics`, `SleepButton`, `sleep.ts`,
  `queue.ts`, `volume.ts` and `PlayerBackdrop`: the sheet slides up over the window from the
  dock's track info (the web's 300/34 spring) and closes with its glass chevron or Escape;
  artwork breathing with playback (1 ↔ 0.86), title and artist (or the error), the scrubber
  (drag, click, arrows, elapsed and remaining), shuffle, previous, the tinted play button,
  next, repeat (off, all, one), volume on the web's squared curve with mute, and Up/Down, M, K
  as on the web. Beside it "Lời bài hát" (synced lyrics from `/lyrics`, the LRC parser ported
  with its tests, the lit line 0.25 s early and centred unless the listener scrolled in the
  last 4 s, a line pressed seeks there; plain, instrumental, none, loading, error states) and
  "Hàng chờ" (played, playing with the bouncing bars, up next with drag-to-reorder by the
  grip, arrow keys on the grip, remove, clear; it opens on what is playing). The sleep timer
  popover: the snapping wheel, presets, "Hết bài này", the countdown ring with +5 and +15
  minutes. The backdrop: the web's five drifting, swelling blobs in the artwork's colours,
  painted on the CPU into a small picture (as the aurora is) at 30 frames a second while the
  sheet is up. Pure logic has tests (`lyrics.rs`, `sleep.rs`, `player::queue`,
  `player::volume`, the backdrop's easing).
  - Decided: the window always uses the web's wide (`lg`) layout, two columns; a track whose
    clip ends before it has played a second is reported as failed instead of skipped, or the
    queue would run through every track in a moment (seen in headless runs, where clips end
    at once).
  - Verified: headless snapshots of the sheet over a playing chart track (lyrics, queue, a
    drag that moved a row two places, the sleep popover and a running countdown, Escape
    closing the popover then the sheet, a pressed lyric seeking to 0:20 and lighting its
    line, mute, shuffle and repeat-one); in a real window, the lit line followed playback in
    the log (lines 0–3 at 1.5, 5.0, 8.5 and 11.4 s).
  - Not verified: moving the window by the sheet's top band, the bars bouncing and the
    artwork breathing while sound plays (headless clips do not play), the sleep timer
    actually pausing after its time.

- 2026-12-10 — **Windows client: paused by the owner** with two ports unfinished. To resume:
  - Windows integration (SMTC and media keys, one instance, the exe's icon and version, the
    Inno Setup installer, memory work), by Muse Ember: finished 2026-12-11 on the merged
    branch `desktop/windows-integration-wip` (in the OpenCode worktree
    `~/.local/share/opencode/worktree/84757a/kind-lagoon`) — dist package built, installer
    install/launch/uninstall tested, SMTC and media keys re-verified in a real window on
    the merged code; exe/installer sizes and memory in `apps/desktop/README.md`.
  - Home page fed by the library (port `library/taste.ts`, `playLog.ts` and the mix page, fill
    `browse::taste`): done 2026-12-11, see that day's entry below.
  - Merged and checked so far: home, charts, search, artist, album, playlist and genre pages,
    back navigation, the library and its sync, the Now Playing sheet; 113 tests, clippy clean.

- 2026-12-10 — **Windows integration and packaging** (`apps/desktop`): SMTC media overlay
  and media keys, one instance, exe icon/version resources, a per-user Inno Setup installer,
  and the size/memory measurements (exe 31,429,632 B; installer 12,825,320 B). Details and
  numbers in `apps/desktop/README.md` ("Windows integration and packaging"). Finished and
  re-verified on the merged code 2026-12-11.
  - Verified (2026-12-11): `scripts/package.ps1` builds the dist exe and installer; the
    installer silently installs per user to a temp folder (installed exe byte-identical,
    version 0.1.0.0 read back), creates Start menu + desktop shortcuts and the Apps &
    features entry, launches, and silently uninstalls clean (folder, shortcuts and entry
    all gone, exit 0). In a real window against the local server (debug build,
    `--window-script`), the system session (`musify.exe`) showed the playing track's title,
    artist, Playing status, second-bucketed position and length (incl. Changing while
    loading), and synthesized system play/pause/next media keys drove the player both ways.
    A second plain launch exited in 216 ms (exit 0) while the first instance kept running.
    `cargo fmt`, clippy (`-D warnings`) and 117 tests pass.
  - Memory (settled, home loaded, signed in): 257.8 MiB private (release) / 261.5 MiB
    (dist), ~0 % CPU, 19–20 threads, cold start to window 139–310 ms. A startup burst
    (~458 concurrent artwork fetches, one Rune task thread each) peaks at ~350 MiB /
    458 threads and drains over ~45–85 s, so short settles read high. The settled rise over
    the pre-merge 146–156 MiB is the merged home's artwork (wanted for every shelf item,
    kept to 500 at 2× decode in `art.rs`), not this feature — SMTC/icon/single-instance add
    no measurable memory and the wgpu block policy is unchanged; bounding fetch concurrency
    or the keep bound sits in merged feature files and is left as a follow-up. While
    playing (debug build, sampled 13–17 s in, burst still draining): 340.7 MiB private,
    6.6 % of one core.
  - Not verified: seek-back from the overlay slider (the session API offers no try-seek;
    the handler shares the proven button path), steady-state release-build memory while
    playing (script tooling exists only in debug builds; window runs kept under 20 s),
    tray icon and auto-update (not built; already listed under desktop work).

- 2026-12-11 — **Windows client: the home page reads the library**, and mix cards open the
  mix page (`library/taste.rs`, `library/play_log.rs`, `browse.rs`, `views/home.rs`,
  `views/mix.rs`).
  - Built: `taste.ts` ported whole (the genre rules and word lists, whole-word matching with
    the web's Unicode boundaries and simple case folding done by hand, credit splitting,
    seeds, artists, genres, exclude, signature, `describeTaste`), with the web's tests and
    more. It was checked against the web's own `taste.ts`, run by Node, on two random
    corpora of 4 000 titles and 400 libraries of up to 200 tracks: every genre list, split,
    taste and description matched. The timed play log (`playLog.ts`): every counted play,
    with the web's `{ id, at }` rows and one copy of each track, as JSON lines appended to
    `play-log.jsonl` in the library folder; read on a worker at launch, pruned to the web's
    100 000 plays on the first write and every 500th. `browse::Home` is made again whenever
    the library, the counts or the log change: "Vừa nghe" (with "Lịch sử"), the Conclude
    shelf in season, the mixes, "Gợi ý cho bạn" (from the taste snapshot the shelf opened
    with; "Làm mới" turns while it fetches and the last shelf stays meanwhile), "Vì bạn đã
    nghe", the week strip, and the page's art for the aurora (`usePageArt`). The mix page
    (`/mix/:id` as `Route::Mix`): the card snapshot, today's discover and artist mixes
    fetched once and kept in `mixes.json` (`mixMemory.ts`), local mixes as they are, "Phát"
    and "Trộn bài" with the player's shuffle mode, the empty and error states.
    `creditedArtists` (stats.ts) is now ported exactly (it split on whole tokens). The
    suggestion shelves asked for row-sized covers while drawing card-sized ones; they ask
    for card covers now.
  - Decided: the play log is one append-only file rather than two documents rewritten on
    every play, so a play costs one line however long the log grows; a track rides on the
    line where it is new or renamed. The home page's parts are cached and made again from a
    hash of what they read, not on every frame.
  - Verified: 138 tests with the Windows integration merged (taste, the play log with a file
    round trip, mixes, kept mixes, credits), clippy clean; headless renders of the home page with a seeded library (`RUNE_DIRS_ROOT`)
    showing every section, the discover, artist and "Nghe lại" mix pages, "Làm mới" busy and
    then a new shelf, back from a mix page, and "Trộn bài" starting a random track after
    signing in as the QA listener (whose account library took the seeded one in its merge).
  - Not verified: a play counted in a real window landing in the log and the week strip (it
    needs 30 s of sound; the hook is one line beside the counts, and the file path is
    tested).

- 2026-12-11 — **Windows client resumed; artwork fetched as it shows.** The Windows
  integration (media overlay and keys, one instance, icon and version, the per-user installer)
  was finished by its sub-agent on current `main` and merged. Its measurements showed the
  merged home page starting ~460 artwork downloads at launch, a thread each, peaking near
  350 MiB and resting at 258 MiB. `src/art.rs` now notes list pictures and fetches each when
  its cover comes on screen (Rune's `on_intersection`), with six downloads at a time, newest
  first, decoded pictures kept within 96 MiB, and large covers fetched at once. Release build
  against the local server: 149.5 MiB private at rest (peak 152.6 MiB, 36 threads), 0 % CPU.
  Verified headless: the top of home fills, and covers scrolled into view arrive.

- 2026-12-11 — **Windows client: installer built from `main` (16c4550)** for the owner to try.
  `scripts/package.ps1` gave a 30.2 MiB dist exe and a 12.3 MiB `Musify-Setup-0.1.0.exe`
  (SHA-256 C8285F0CC91E37562491BCB6E5C5E5A76742B2E00740B67F1C74DEB35FF63799). Verified: a silent install into a scratch folder carried the same
  exe, it opened in 220 ms against the local server, and the silent uninstall left no folder,
  Apps & features key or Start menu shortcut. At rest the installed copy holds 196.3 MiB
  private, against 156.7 MiB for the build before the library-fed home page in the same run:
  the new first screen shows more pictures (four tile covers per mix card). Shrinking that
  (decoding mosaic quarters at the size they draw) is open; playing memory in a release build
  is still unmeasured.

- 2026-12-11 — **Windows client: artwork kept as the square it shows, at the window's scale.**
  Correction to the entry above: the "40 MiB more for the library-fed home page" came from
  single runs. Alternating the shipped build with the new one, three runs each (45 s settle),
  the shipped build held 139.4–144.7 MiB and the new one 133.9–135.1 MiB; the same shipped exe
  had read 196.3 and 184.6 MiB earlier in the hour. `src/art.rs` now decodes each picture on its
  download thread with the `image` crate Rune already builds in (limited to 4096 px and 64 MiB;
  anything else goes to Rune's decoder), keeps the centred square every cover draws, and sizes
  it by the largest its kind is drawn at (thumbnail 72 pt, new mosaic quarter 152 pt, card
  240 pt, player cover 576 pt) times `Tx::scale`, instead of a fixed 2× of smaller sizes. A
  window moved to a sharper display fetches what is too small again. On this 100 % display a
  card holds 240 px instead of 400, and video stills are sharper than before (they had been
  fitted by their long side, so a card stretched 225 px of height). Exe +0.4 MiB. Verified:
  checks pass (143 tests), headless renders at 1× and 2× fill and read sharp. Not verified: a
  window moved to a display of higher scale (the refetch on a scale increase has not run).

- 2026-12-11 — **Windows client: installer rebuilt at 4a0c74e** (cropped artwork at the window's
  scale) for the owner: 30.3 MiB dist exe, 12.3 MiB `Musify-Setup-0.1.0.exe` (SHA-256
  4A14F676289F70B4C159151495531A3D8D22EF5F48A79DD2D820134A9EFFEC6B). A silent install carried
  the same exe, it opened in 157–225 ms, and the silent uninstall left nothing. Memory read
  174.3 MiB on the first launch (CPU still 0.62 %, the page not at rest) and 135.5 MiB on the
  second. Every high reading so far came on a first launch after a pause: worth finding out
  what is still loading then (open).

- 2026-12-11 — **Songs that stop: the server's audio lookups, from the production logs.** The
  owner had reports of playback stopping. The live server's log (2026-12-06 to 12-11) shows
  songs stopping after their quick opening whenever yt-dlp could not give the whole file:
  `visionos` was bot-checked for minutes at a time (12-08 13:18, 12-10 13:22 and 14:00),
  `web_music` offered only the 360p video file, and the cookies were signed out (every start
  said so), so the CDN refused every address the cookie way gave. Four things in the server
  made that worse; all changed (`apps/server/src/stream`):
  - One CDN refusal at the join set a way aside for 15 minutes, and once all three were aside
    a lookup tried only the first, so a bot check on it had nothing to fall back on. Every
    lookup now tries every way, set-aside ones last; the CDN sets a way aside only at its second
    refusal in a row, and a served address brings the way back. The join asks up to three
    fresh addresses (in the logs a fresh one was served every time). Last resort when no way
    offers the audio alone: the video file, which a track not begun in another encoding plays
    whole; a begun one stops with "Nguồn âm thanh đổi giữa chừng" and the web player picks it
    up from the video file where the listener was.
  - A failed lookup ended its download. One that failed for a reason that may pass is now
    asked once more after 3 s, well inside the opening's minute.
  - Each browser retry after a song broke off started a new download and asked YouTube again
    (about 30 lookups in two minutes on 12-10, which can only prolong a refusal). The audio
    cache now keeps why a download failed for 20 s, before or after its first bytes, and both
    audio routes answer with it, except after the two-files case (the next download goes
    another way). This replaces the routes' own memory of failures before the first bytes.
  - The cookie way is left out, with a warning at start, while the cookies are not a
    signed-in session.
  New log lines: `audio carried on from the whole-file address` for each join that works, and
  `issued_apart` on each refusal (whether the address went to a different outgoing address of
  the server than the quick start's; Railway sending from several would explain refusals by
  chance). Tried locally (yt-dlp 2026.11.23, no JavaScript runtime) which other player
  clients could be ways: only `android_vr` and `android` answered, with the same video file,
  so none was added. yt-dlp's "This video is unavailable" now counts as unplayable (it was
  taken for a refusal and asked again). Verified: checks pass (Rust 256, web 372, Express 5);
  a fresh local server with its own database and cache, given a signed-out cookies file,
  warned and left that way out, played two songs it had never fetched to the last byte through
  the quick start and the join (about 4 s each, both joins logged), and answered a video that
  does not exist after one lookup (3.2 s), then again in 3 ms without asking YouTube. Not
  verified: a bot check or a CDN refusal for real (neither can be had from here; both paths are
  unit-tested). Pushed with the Windows client's 23 unpushed commits (`5544aae..5816a5e`) and
  deployed on Railway as `cece1b4d` (03:57 UTC; the push itself deployed nothing, see the
  watch paths in DEPLOY.md): health 200, and the start log leaves the cookie way out
  (`ways=visionos; web_music`) because the live cookies were still signed out. The owner
  then stored a fresh signed-in export (youtube.com only, 26 cookies, `SID`,
  `__Secure-1PSID` and `LOGIN_INFO` present; checked by name, values never read) and the
  local copy was deleted; Railway redeployed as `b0321721` (04:07 UTC), whose start log says
  "YouTube cookies: in use" with all three ways. Not verified: a whole song played on the live
  server since (needs a signed-in listener; the cookie way is only asked when the other two
  fail). The player-side half (moving on to the next song when one cannot play, rather than
  stopping) is not done.

- 2026-12-11 — **Windows client: the owner's first feedback on the installed app.** Four
  reports: the timer did not move while music played, popups showed something wrong before
  they showed right, the search page's colour blobs looked bad, and the app lacks the
  equalizer, the account page and the web's polish.
  - **Popups** (`src/glass.rs`, `views::glass_panel`): a surface that fades is an isolated layer
    in Rune, and the pane of glass inside it read an empty backdrop until the fade ended, so
    every popup opened (and closed) as a dark slab with no rim and then turned to glass. The
    panel is now the lens itself (`glass::lens`, with `effect_applies_opacity`), the shader
    fades the lens with the panel's opacity, and `pane_with` is gone. Recorded at 60 fps in a
    real window: the account menu fades in with its glass and rim from the first frame.
  - **Search tiles** (`views/search.rs`): the light now sits inside a dark pane clipped to its
    corners, with more gradient stops for the edge the web's lens blurs, a top-lit rim, and the
    web's hover drift (one scale about a pivot that lands where `translate -38% 18%; scale
    1.45 1.25` does, 600 ms `ease-out-soft`). It no longer sticks out above the tile.
  - **The timer** (`src/player.rs`): not reproduced. Against the local server the installed
    build's exe (dist profile, through UI Automation) and a release build kept time through
    play, pause, resume and a seek, also behind a proxy that throttled audio to 40 KB/s (the
    track took 16 s to open there, then kept time). Railway's log for the owner's play
    (lMQH_xmx1zE, 03:14 UTC) shows one HEAD and three 206s and no error. Two causes the code
    allows are closed: Rune keeps an audio clip's `time` where the last seek put it when it does
    not know the file's length (a seek froze the bar), and a length read off part of a file
    would clamp the bar near the start. The bar now reads Rune only when the file's length
    agrees with the catalogue's (within 5 s or 5 %), and otherwise the app's own clock, which
    runs while Rune says Playing; `duration()` takes the catalogue's in that case. Open: if the
    owner sees it again, what the bar shows (0:00 or a fixed time, and the total).
  Verified: 145 desktop tests (two new), fmt and clippy clean, headless and real-window renders.

- 2026-12-11 — **Windows client: the account page** (sub-agent, own branch), for the owner's
  "Không có trang cá nhân". `src/account.rs` (state, workers, toasts), `account/model.rs`
  (names, initials, the forms' checks, device labels, `vi-VN` times and counts),
  `account/listening.rs` ("Thói quen nghe"), `account/avatar.rs` (crop, scale, encode a
  picture), `views/account.rs`; following `features/account/*` and `account/*` on the web.
  Signed out: "Đăng nhập" / "Đăng ký" (a request for an admin to approve) and "Quên mật
  khẩu?" when the server sends codes. Signed in: picture (set, change, remove, through
  Windows' Open dialog: Rune's `native-file-dialog` feature, no new crate on Windows), name
  edited in place, e-mail, counts, the sync line (`sync::Status`), "Đăng xuất", password,
  devices and signing them out, "Xóa tài khoản" for everyone but the owner. Beside it what
  the device has heard, with "Xóa số liệu trên thiết bị này" (`Library::clear_stats`,
  `PlayLog::clear`). The nav's account button opens the page signed out and its menu leads
  there signed in; the picture shows in the button. A saved session the server cannot be
  asked about at launch shows "Đang ngoại tuyến" and is tried again each minute. Differences
  are under "Missing in the Windows client". Verified by headless runs against the local
  server: signed out (sign-in, register with its three checks and a real request,
  "Quên mật khẩu?" through both steps with the log mailer), signed in as the QA listener
  (counts, sync line, devices, seeded stats, name editor, password check, picture uploaded
  and removed again, the nav menu), and on two throwaway accounts made for it and deleted
  through the page at the end (password changed, signed out and back in with the new one,
  wrong password on delete, rename saved, one device and then all others signed out, stats
  cleared). 162 desktop tests (17 new), fmt and clippy clean.

- 2026-12-11 — **Windows client: the web's type, motion and colour** (the owner found the app
  "lackluster" next to the web).
  - **Type** (`theme::FONTS`, `theme::font`, `assets/fonts`): the web's two fonts, Be Vietnam
    Pro (400, 500, 600, 700) and Bricolage Grotesque (variable), subset with fontTools to
    Latin, Latin Extended and Vietnamese and built into the exe in place of Rune's Inter (its
    `embedded-fonts` feature is off; the desktop now lists the Rune features Windows uses).
    `font::display_face` is the web's `font-display` (84 % width, -0.02 em); page titles take
    the web's fluid `clamp(2.5rem, 7vw, 5rem)` extrabold at leading 0.95, and shelves,
    sections, the charts' lead, the Now Playing title, the sleep wheel, lyric lines and row
    numbers take the display face where the web does. The OFL licences go into the installer
    (`{app}\licenses`). Release exe 38.5 MB, 1.25 MB less than with Inter beside the new fonts.
  - **Aurora** (`src/aurora.rs`): the lights drift and swell on the web's `breathe` cycles (the
    same periods, delays and easing), painted ten times a second (each step moves a pixel by
    under one level), still under Reduce Motion and while the sheet covers the field. (The
    0.8 % of a core at rest first measured here was wrong; see "the aurora's idle cost".)
  - **Colour** (`theme::palette_from_rgba`): the web's `paletteFromPixels` ported (twelve hue
    bins over a 32 × 32 sample, up to four hues 40° apart, neighbours to fill, none for grey
    art). It lights the field and the Now Playing backdrop in place of the quadrant averages,
    and the accent now takes its hue (`hsl(h 82% 76%)`), fading with the field over 1.4 s; the
    tinted glass follows (`glass::set_accent`). The charts and library pages hand the field
    their art as the web's do. A grey cover no longer re-reads its pixels every frame.
  - **Motion** (`ui::rise_in`, `ui::pulse`, `ui::playing_bars`, `ui::collection_card`): rows
    rise in (12 pt, 420 ms, 22 ms apart for the first fifteen) and leave at once; loading
    placeholders pulse; the playing row's bars bounce everywhere, not only in the sheet; cards
    grow only their cover under the pointer (300 ms) and show the web's play button or list
    mark at its corner. The two `CollectionCard` builders are one.
  - Gotcha (README, "Check it"): Credential Manager keeps one session per server address for
    every copy of the app, so isolated `APPDATA` runs against the same local server share it.
  Verified: 148 desktop tests (five new), fmt and clippy clean; headless renders of home,
  charts (accent and field from the chart's lead), library, hover, and the rows mid-entrance.
  Not yet seen with the new type: the Now Playing sheet (the shared local session was signed
  out by another run).
- 2026-12-11 — **Windows client: the account page merged** into `main` with the type, motion
  and colour batch: its titles and figures take the display face, and its placeholders and a
  picture being sent pulse as the web's do. 165 desktop tests, fmt and clippy clean; the
  signed-out page rendered at 1280 × 820.
- 2026-12-11 — **Windows client: toasts.** The account page's toast is now the window's
  (`src/toast.rs`, `views/toast.rs`; the account page hands its messages on at its poll), with
  the web's entrance (`toast-in`: down 12 pt and up from 94 %, 260 ms with a little spring).
  The web's toasts are in at the matching actions: the track menu's favourite, "Thêm vào
  playlist", a new playlist with the track and "Xóa khỏi playlist này"; deleting a playlist
  and clearing the history; and the sleep timer started, turned off and stopping playback.
  167 desktop tests (two new); a menu favourite rendered mid-entrance and settled. The track
  menu gained "Đến nghệ sĩ" (lead artist as the web reads a credit; it closes the sheet and
  opens the artist by name): one more test, and Wham!'s page opened from a library row.
- 2026-12-11 — **Windows client: "Lưu vào thư viện"** on playlist, album and mix pages, as the
  web's `CollectionView` (a new playlist under the page's title with its tracks, each once:
  `model::add_all_to_playlist`, and the toast). Their titles take the display face too (the
  last two headings the type pass missed). 169 desktop tests (one new); a YouTube chart
  playlist saved from its page, toast shown.
- 2026-12-11 — **Windows client: playback decoded in the client, and the equalizer.** The
  owner's first missing feature. "Rune exposes no audio path to filter" held for Rune's media
  `Player` (Media Foundation decodes and WASAPI plays inside Rune), not for Rune: its
  `AudioOutput` plays PCM the app hands it from a render callback on the device's thread, and
  says how many frames the device has played. So the client decodes the music itself
  (`src/audio/`, README "Playback"):
  - **Ways weighed.** Media Foundation's source reader through the `windows` crate (system
    decoders, HE-AAC too, nothing added to the exe; but a COM byte stream to write, MF's DLLs
    to load by hand as Rune does, and MF's own reading of these zero-length fragmented files
    to trust for start-up and seeking); symphonia's MP4 reader (scans every top-level box of a
    seekable file before the first frame, which over HTTP fetches nearly the whole file, and
    seeks without the `sidx`); Rune's `AudioClip` (decodes a whole file, once it has all
    arrived). Chosen: a small reader for the server's fragmented MP4 (`mp4.rs`: header, `sidx`,
    one `moof` at a time; a far seek reads only the fragment it lands in) and
    `symphonia-codec-aac` for AAC-LC, pure Rust.
  - **The time** is the frame a seek landed on plus what Rune says the device has played
    (latency-adjusted). It holds while bytes are late (nothing reaches the device, nothing is
    heard), while paused, and after the end. The app's own clock and the length checks of the
    previous entry are gone; the length is the file's (`sidx`), else the catalogue's. For the
    frozen-timer report: the bar can now stand still only while the device plays nothing.
  - **The equalizer** (`equalizer.rs`, `views/equalizer.rs`, `audio/filter.rs`): the web's ten
    bands, Q 1.41, shelves at the ends, twelve presets with their Vietnamese names, the preamp,
    "Đặt lại", the curve, double-click to zero, on/off; changes glide with the web's 20 ms time
    constant; a curve that would lift any frequency above full scale has its preamp lowered by
    the rest, so it never clips. Kept between launches. Volume and mute go through the same
    stage and glide instead of stepping. Opened from the Now Playing sheet (a sliders button
    beside the sleep timer, lit when on).
  - **Start-up**: every track started ~2.2 s after the press in development, before and after
    this change: `localhost` resolves to `::1` first, the local server listens on IPv4 only,
    and Windows takes 2 s to give up on a refused connection. `stream::open` now asks for IPv4
    when the host is `localhost`; a cached track is heard ~0.1 s after the press (stream 2 ms,
    header 5 ms, the device 51 ms). `api.rs` pays the same 2 s once per connection; left to
    its owner (another branch is working in it).
  - Dependencies: `symphonia-core`, `symphonia-codec-aac` (and `lazy_static` under them).
    Release exe 38,807,552 B (5816a5e) → 39,586,304 B (+0.74 MiB).
  Verified: 187 desktop tests pass (one ignored, run by hand), `cargo fmt` and `clippy
  --all-targets -D warnings` clean. Unit tests: each band's response at its centre within
  0.5 dB of its gain at 44.1 and 48 kHz, unity and bit-exact passthrough when flat, no preset
  (nor every band and the preamp at +12) above 0 dB after the safe preamp, a sine through the
  chain within 0.1 dB of the drawn curve, glides with no step above 0.01, the ring's rollback
  and gaps, the demuxer on built files (a far seek reads under a quarter of the file), and the
  engine against Rune's silent output (the time holds through a stall and a pause, then moves
  on). Offline, a real 253.9 s track from the server's cache through the demuxer, decoder and
  filters (`MUSIFY_CHECK_M4A=… cargo test -- --ignored real_music`): decoded in 1.07 s; Rock,
  Giọng hát and Tăng trầm heard within 0.18 dB of their curves at every band centre to 8 kHz.
  Real window, scratch app-data folders, 10 % volume, each run under 20 s, killed by PID: the
  bar 0 → 1.77 s playing, held at 2.03 for 2.2 s paused, resumed, a seek to 120 read 120.51
  0.6 s later, a seek back to 30 read 30.52; the last 4 s of a track ran to 179.01, the next
  started at 0:00 with its own length (300.05); repeat one went 179.28 → 0.51 on the same
  track without refetching; the dialog opened through its button, Rock lit its pill, set the
  faders and the curve, and `equalizer.json` held what was chosen; the next launch's button
  read "Bộ chỉnh âm: đang bật". Playing memory, release, three alternating runs: 155.5–163.5
  MiB private with the equalizer off or on, 159.0–162.4 MiB with Rune's player before;
  34–38 threads, 39–41 before.
  Not verified: by ear beyond 10 % volume; an HE-AAC-only track (none found; refused with
  "Không tải được bài này"); a real slow or dropping network with this engine (the stall is
  tested against Rune's silent output, which runs the same state machine); SMTC's timeline by
  hand (it reads `Playback::time()` as before).
- 2026-12-11 — **Windows client: the equalizer merged** into `main` beside the account page,
  the type and motion batch and the toasts (conflicts only in `glass.rs`'s marks, PORTING and
  this file). 211 desktop tests (one ignored), fmt and clippy clean. Headless, signed in, a
  played track's bar moved 8 s in 8 s on Rune's silent output. Reviewed: the render callback
  takes the ring's lock only around the copy, the decoder decodes outside it, and the chain's
  lock is shared only with a track's set-up. The desktop asks for `?fmt=m4a` at best quality,
  which the server answers with AAC-LC (itag 140) whenever YouTube has it; HE-AAC (itag 139)
  comes only for low quality, which the desktop never asks for.
- 2026-12-11 — **Windows client: the track menu's queue entries, and the local API over IPv4.**
  "Phát tiếp theo" and "Thêm vào hàng chờ" head the track menu as on the web
  (`queue::insert_next`, `queue::append`, the web's `insertNext` and `append`; with nothing
  playing, the track plays), each with its toast. The equalizer dialog's title took the
  display face (it came after the type pass). `Api::new` asks `localhost` over IPv4, as
  `stream::open` already did, so a development build no longer waits 2 s on `::1` for each
  new connection. 213 desktop tests (two new); headless, signed in: a library row played
  next landed right after the playing track in the sheet's queue, and the toast showed.
- 2026-12-11 — **Windows client: the aurora's idle cost.** After the merges the release build
  at rest on the home page took 10–11 % of one core, all of it on the UI thread: each breath
  of the aurora flagged the state as changed, so the whole page was built again ten times a
  second. A new picture in a `Pixels` already wakes the window and is drawn without a view
  build, as the sheet's backdrop has always relied on, so the breath no longer flags it
  (4.7 %). The lights now also hold where they are while the window is behind another one
  (`App::on_focus`, `aurora::Breath::Hold`) and pick up from there on their own clock rather
  than jump; Reduce Motion still rests them. A test keeps a 10 Hz step under one level per
  pixel (5 Hz would step two). Release build, home page: 2.7 % of a core in front signed
  out, 6.5–10 % signed in (the four glass stat cards redraw with every breath), 0.2 % behind
  a Notepad window, 153 MiB private. Headless with the window blurred, the field
  stood still from 14 s to 20 s. 215 desktop tests (two new).
- 2026-12-11 — **Windows client: installer rebuilt at eb526c0** for the owner to try the
  equalizer, the account page, the client's own playback and the web's look:
  `scripts/package.ps1` gave a 31.2 MiB dist exe and a 12.5 MiB `Musify-Setup-0.1.0.exe`
  (SHA-256 `14BA74BE5CB5895710F345625A19BAA2C5F630525890EA70FA6451981FD40921`), with the
  fonts' OFL licences in `{app}\licenses`. The dist exe, against the local server with scratch
  app data, opened signed in on the home page; at rest 6.6 % of a core in front and 0.16 %
  behind another window, 151–157 MiB private. Not played in the dist build (it would sound on
  the owner's speakers at 60 %); the playback code has no `unsafe`, and the release build
  played in a real window.
- 2026-12-11 — **Windows client: the admin page merged** (sub-agent, Sonnet 5.5 xHigh, wave 1;
  its own branch, one commit `35ea1d3`). All six sections of `features/admin/` (overview,
  sign-up requests, accounts, announcements, Conclude, the server) behind `Route::Admin(Tab)`,
  a small query cache tagged by account (answers kept five minutes, asked again after a
  change), dialogs and drop-down lists on glass marks 80–81. 25 new tests (246 in all), fmt
  and clippy clean after the merge. The agent rendered every section signed in as the QA admin
  at 1280, 1920 and 920 wide and ran each mutation on throwaway accounts and notices, then
  removed them and put the sign-in rule back; reviewed here from its frames. Gotcha: two
  agents testing at once hit the local server's 15 sign-ins per 15 minutes. Also found and
  deleted: six of yesterday's scratch scripts still holding a QA password.
- 2026-12-11 — **Windows client: Settings and appearance merged** (sub-agent, Sonnet 5.5
  xHigh, wave 1; commits `1e275bf`, `f5c874e`). What it built and where it differs is under
  "Missing in the Windows client". Merge: both branches added a route (`Admin`, `Settings`);
  kept both. The admin link moved from the account menu to the settings popover, under the
  account row, where the web's `GlassSettings` has it. 333 desktop tests (about 87 new), fmt
  and clippy clean. The agent checked the settings document's sync both ways against the
  local server (revision 1 sent; espresso, amber and clarity 0.4 set through the API arrived
  on the next sign-in) and `player.json` / `settings.json` on disk; the native Open dialog
  and a real window were not checked. Reviewed here from its frames (settings page, popover,
  light library, the sheet in "Giấy" with "Lưu chuyển").
- 2026-12-11 — **Windows client: Conclude and the notices merged** (sub-agent, Sonnet 5.5
  xHigh, wave 2; commits `d06a4da`, `c8944de`). What they are and where they differ is under
  "Missing in the Windows client". Merge with the settings port: kept both sides' routes,
  fields and modules; the nav is bell, settings, account as the web's `NavBar`; the notices
  row moved from the account menu into the settings popover (above "Quản trị"); reduced
  motion is read from `s.appearance.reduced`. Glass marks: the mood and genre tiles take
  100–399 (`GENRE_TILE` plus 0, 100, 200), which the blocks handed to the agents overlapped;
  Conclude moved to 400–402 and the notices to 410–411, and `glass::mark` lists every
  feature's block. 397 desktop tests (65 new), fmt and clippy clean. Checked here headless,
  signed in as the QA listener in the light scheme: nav order, popover, the notices page; the
  agent walked all twelve pages on a seeded log, the admin preview, the banner, the poster
  through the scripted Save dialog and real-window clipboard copies. It recorded 27 plays on
  the QA listener (no API removes plays) and deleted its test notices.
- 2026-12-11 — **Windows client: downloads, playlist import and the library's export and
  import merged** (sub-agent, Sonnet 5.5 xHigh; commit `33ad08c`). What they are and where they
  differ is under "Missing in the Windows client". Merge: only the README's file table clashed;
  the maintenance banner, which was on main only, got its "Nhạc đã tải về vẫn phát được khi
  máy chủ tạm dừng." line here. 480 desktop tests (the web's `downloads/model`, `importing`
  and `transfer` tests ported, a fake HTTP server for the fetch's failures), fmt and clippy
  clean. The agent played a downloaded track with the server address pointing at a closed
  port (opened at once, seeked both ways, lyrics from disk), saw no `/api/stream` request for
  a kept track, round-tripped an export through the web's own `parseLibraryFile`, and ran
  each import source; it put the QA listener's library back as it was afterwards. Its
  sign-ins left extra "Windows" device sessions on that account (`qa-accounts.mjs delete`
  clears them). Reviewed here from its frames.
- 2026-12-11 — **Windows client: no black glass when a page or popup opens** (owner's report,
  with screenshots from the installed 0.1.0: the home page's stat cards black for about a
  second, then glass). Every element Rune mounts after a click fades in, and a fading element
  is an isolated layer whose glass sees only that layer, not the window. Pages and Conclude's
  screen now land whole (`glass::host_whole`: no fade, no entrances inside, as the web swaps
  pages; the nav's highlight still flies); the layers of the settings popover and of the
  equalizer, admin and notice dialogs no longer fade (`glass::host`), so only their glass and
  scrim do; the sign-in and delete-account dialogs had their glass inside the fading scrim and
  now sit beside it. Given up for it: track rows no longer rise in when a page opens or a list
  is re-sorted. Checked headless at 30 fps: the new page's title is at full brightness on its
  first frame (it climbed from 72 to 245 over 0.3 s before), the popover and the equalizer
  still fade and scale in. The rule is in `PORTING.md`. In a real window (GPU), driven by
  posted clicks (Xếp hạng, then Trang chủ) and grabbed with `PrintWindow` every 25–110 ms: the
  installer's build (eb526c0) showed the first stat card at luminance 22 (black) from 0.17 s to
  past 0.8 s after the click; this build shows it as glass (54, the backdrop through it) from
  the first frame, 0.08 s after the click, with the title at full brightness.
- 2026-12-11 — **Windows client: Listen Together merged** (sub-agent, Sonnet 5.5 xHigh;
  commits `87eb95c`, `9e36429`; the machine rebooted mid-run, the agent resumed from its
  worktree). What it is and where it differs is under "Missing in the Windows client". New
  dependencies: `tungstenite` 0.29 with `rustls` and `webpki-roots` (already in through
  `ureq`); exe +1.5 MB. Merge: only the README clashed. 558 desktop tests, fmt and clippy clean.
  The agent ran a second member (`room-peer.mjs`) against the local server and Express: the
  client hosting (peer joins and follows pause, seek, next; chat and mentions both ways; ending
  the room), following (the room's track and position, pause, seek, track change, detaching
  and coming back, refusals over the sheet), a guest leading, suggestions and handing over the
  host, a cut connection (reconnect, then give up after six tries), the invite page signed out
  in "Giấy"; it deleted every peer account, including one a reboot left behind.
  `room-peer.mjs` read the admin account from `backend/.env`, which the Rust server no longer
  uses: it now reads `apps/server/.env` like the other scripts. Checked here: the lobby on the
  merged build; at 920 wide the nav, now with "Nghe chung", runs into the back button and the
  caption buttons (next).
- 2026-12-11 — **Windows client: the nav fits a narrow window.** With "Nghe chung", the bell
  and the settings button the capsule is 810 points signed out (854 signed in), and centred in
  a window under about 1150 it ran into the back button and the caption buttons (seen at 920,
  the smallest window). `nav::fit` now drops the name below that, and below about 1060 takes
  the web's phone capsule: each page's icon over an 11-point label. Snapshots at 920, 1050 and
  1115 wide, signed out; the thresholds count the bell for a signed-in window (tested).
- 2026-12-11 — **Windows client: relax mode merged, so all eight missing features are in**.
  - Who built it: a sub-agent (Sonnet 5.5 xHigh), branch commits `5a737bb` to `d48eca1`.
  - What came with it: the audio analyser and the sheet's "Theo nhịp"; the sheet is described
    under "Missing in the Windows client". No new dependency (the FFT is written by hand); the
    exe grows by 1.2 MB.
  - The agent's CPU figures (release, real 1280×820 window, the desk layout):
    - 4.2–4.7 % at rest in front, 0.1 % behind another window.
    - 15.7–19.9 % playing, from 11.9 / 23.3 % before it put every picture on one 30 Hz grid
      and held the app's aurora while relax mode covers it.
    - 40.6 % with every wave style at once.
  - Merge: `app.rs`, `main.rs`, `player.rs`, `views/mod.rs` and `PORTING.md` clashed; both sides
    were kept. The screen, its backdrop and its menus now use `glass::host`/`host_whole`, and
    the toast over the sheet is the sheet's own here too.
  - Found in a real window and fixed: the two scenes (page and relax screen) sat side by side in
    a row (`el()` is a row). While the circle ran, the one that stayed slid across the window.
    The page also came back by fading in from black, so the hole was dark for about 0.2 s.
    Both scenes are now pinned over the whole window, and the page mounts whole when relax mode
    closes.
  - Checked in a real window by posted clicks and `PrintWindow` frames: the circle opens from
    "Chế độ thư giãn" in the settings popover and closes from "Thoát", the page stays put, and
    the glass in the hole shows the backdrop from the first frame.
  - 684 desktop tests; fmt and clippy clean.
- 2026-12-11 — **Windows client: installer 0.2.0** (owner: "Build bộ cài", then "Cài đè luôn
  đi").
  - The version is now 0.2.0 everywhere it is written: `Cargo.toml`, the `.rc`, the manifest,
    `musify.iss` and `package.ps1`. The README says to bump all five together.
  - `scripts/package.ps1` built it from `ed767b6` (the `dist` profile, fat LTO).
    - Build time: 13 min 9 s, with Rune rebuilt for the new dependencies.
    - Exe: 36,772,352 B. Installer: 14,805,026 B, sha256 `4A3B64D0…FB9F5`.
  - Installed silently over the owner's 0.1.0 in `%LOCALAPPDATA%\Programs\Musify`.
    - Apps & features now reads 0.2.0.
    - The installed exe matches the build byte for byte.
    - The Start menu and desktop shortcuts are kept.
  - It opened signed in against the live server: home with stat cards as glass, and the nav with
    "Nghe chung" and the bell.
- 2026-12-11 — **Windows client: first public release** (owner: "Tạo release").
  - [`windows-v0.2.0`](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.2.0) on
    `huuunleashed/Musify`, at `c3ada10`, marked latest, with `Musify-Setup-0.2.0.exe` attached.
  - Downloaded anonymously, its SHA-256 matches the build.
  - The first notes spoke of "the eight features the client lacked", which means nothing to
    someone downloading it (owner). They were rewritten for a newcomer: what Musify is, what
    the app does, how to install it, the SmartScreen warning, the hash.
  - How to publish the next one is in `apps/desktop/README.md` ("Installer").
- 2026-12-12 — **Songs stopping again: the live server's cookies were signed out** (owner:
  "Đang nghe cái bị dừng", in the Windows app, 14:19 local time). From the live log:
  - The cookie way rescued every bot check up to 12-11 17:49 UTC.
  - At the container's restarts on 12-12 (01:49 and 02:49 UTC) the start script found the
    cookies no longer a signed-in session, about 22 hours after they were stored, and left
    that way out (`ways=visionos; web_music`).
  - At 07:19 UTC YouTube bot-checked `visionos`. `web_music` without cookies offered only the
    360p video file, so each song stopped at the join (about 650 KB in) with "Nguồn âm thanh
    đổi giữa chừng". Four songs in a row did so.
  - The web player carries on from the video file. The Windows client cannot read it: an
    unfragmented MP4 is `Unsupported` in `audio/mp4.rs`, so it stops with "Không phát được bài
    này".
  - Needed:
    - The owner: a fresh signed-in cookies export in `YTDLP_COOKIES_TXT`.
    - The Windows client: read the video file's audio and carry on where the listener was, as
      the web does.
    - Both players: move on to the next song when one cannot play (still open).
- 2026-12-12 — **Windows client: songs carry on from the video file** (owner: "Sửa bản
  Windows").
  - `audio::mp4` reads unfragmented MP4s from the `moov`'s frame table, with the `moov` at either
    end. That is the shape of the 360p video file the server falls back to.
  - `Playback::poll` opens a stream that broke off while playing again where the listener was,
    once a play-through, as the web does. Rune reports the server's switch to another file as
    "remote stream size changed".
  - Tests: three new unit tests (687 pass). An ignored real-file test
    (`MUSIFY_CHECK_MP4=...`) decoded "Breaking Me" whole from two progressive MP4s shaped like
    itag 18: ffmpeg muxed the real AAC at 96 kbps with a 360p video track, `moov` first and
    last. 168.42 s in the table, 168.44 s decoded, and a seek to 100 s landed at 99.9–100 s.
    YouTube refused this machine the real itag 18 (403).
  - End to end, headless, through a proxy in front of the local server
    (`scratchpad/itag18/cut-proxy.mjs`, not kept). It served the real DASH audio, dropped the
    connection at 650,000 B, then served only the video file. The client logged the break,
    opened the track again on the video file and played on past 72 s with no error in the dock.
  - Not verified: the live server's video fallback itself (it needs a bot check).
  - Shipped as 0.2.1. The version is bumped in the five places. The installer built in 8 min 16 s
    (Rune unchanged): exe 35.1 MiB, installer 14.1 MiB, sha256 `D7C21808…60067`.
    - Installed silently over the owner's 0.2.0. The installer closed the running app, which
      was showing the error.
    - Apps & features reads 0.2.1, the exe matches the build, and Musify was opened again.
  - Released (owner: "Đăng lên GitHub"):
    [`windows-v0.2.1`](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.2.1) at
    `79faecb`, marked latest.
    - The notes are 0.2.0's newcomer text, under a line on what is new for someone on 0.2.0.
    - Downloaded anonymously, its SHA-256 matches the build.
- 2026-12-16 — **Windows client 0.2.2: stutters** (owner: "playback sometimes stutter").
  - Live log, 12-12 to 12-16: 5 of 48 songs waited over 6 s for the whole file's address, the
    longest 15 s. Cookies are still signed out. The container's restarts are its sleep setting.
    Windows' event log has no Musify crash or hang.
  - Cause: the decoder thread also fetched ahead. While the server held that request nothing was
    decoded, and the 6 s ring ran dry with about 40 s of the song already here. When the server
    switched files, Rune dropped the cache and the player restarted the track.
  - Reproduced with `audio/stall_tests.rs`: a 12 s join gave 5.9 s of silence in 20 s, and a
    switch of file stopped the engine at 6.1 s. After the change: no silence in either.
  - Changed: `audio::ahead`, a 15 s ring, reopening behind the ring, Windows' audio priority
    (MMCSS) for the output thread, retries when a stream will not open, seeks that interrupt a
    waiting read, recovery from a lost sound device more than once and for kept tracks, passing
    over a track that cannot play, and a local `playback.log`.
  - Headless against a first song that answers 404: it was passed over and the second played.
  - Not verified: pulling out headphones, a busy CPU, and the live server on a bad day.
  - Installed over the owner's 0.2.1 and released (owner: "Publish it"):
    [`windows-v0.2.2`](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.2.2) at
    `15874ff`, marked latest. Downloaded anonymously, its SHA-256 matches the build (`630FF57C…576D`).
- 2026-12-19 — **Windows client: a song the server cannot get fails at once** (owner: "It keeps
  loading forever").
  - Live server: YouTube answers "Sign in to confirm you're not a bot" to all three ways, the
    cookies' way included, so every song is refused with 503. On 12-18 the cookies' way still
    found songs but their downloads failed. The cookies renewed on 12-17 lasted about two days.
    Needs the owner: new cookies. Nothing in the repository changes that.
  - The client's part: Rune asks again for 35 s when the first request is answered 503, and
    `open_bytes` did that three times: 107 s of spinner for each song (measured against a
    server that answers 503), then the same for the next three.
  - Changed: a 503 to the opening request is final (`stream.rs`), is not tried again
    (`engine.rs`), and the listener is shown the server's own reason, read from the body of one
    GET (`player.rs`). Two tests in `stream.rs`; desktop fmt, clippy and 696 tests pass.
  - Released as 0.2.3 (owner: "Commit and push and release"):
    [`windows-v0.2.3`](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.2.3) at
    `731ef01`, marked latest. Downloaded anonymously, its SHA-256 matches the build
    (`0A6A6584…2CFA`). Installed silently over the owner's 0.2.2; the installed exe matches the
    build and `playback.log` says "0.2.3 started". `npm run check` passed before the push. The
    push built nothing on Railway (only the client and the docs changed).
  - The owner renewed the cookies again: deployment `0da887d0` (14:33 UTC) starts with "YouTube
    cookies: in use" and all three ways. Not verified: no song has been asked for since, so
    whether YouTube still refuses the server is not known, and 0.2.3's message has not been
    seen against the live server.
  - The equalizer bug (Next up, 10) was not reproduced. The dialog opened from the sheet's
    button in headless runs against the local server: at 1280x820, 1536x816, 1024x640 and the
    owner's 2560x1408 at scale 1, with the owner's `settings.json` and `equalizer.json`. Clicks
    posted to a real window were not taken by Rune at all, so they proved nothing. The owner's
    `equalizer.json` was written on 12-18 21:13 local, so something in the equalizer was
    changed then.
- 2026-12-20 — **Handover written** (owner: ending their Claude plan, continuing with another
  agent). `docs/HANDOVER.md` has the state, the queue with how far each open item got (9, 10,
  11 and 8), the release procedure, and the owner's rules that were only in the previous
  agent's memory; `AGENTS.md` points at it. `apps/desktop/scripts/headless-signed-in.sh` is the
  harness the equalizer runs used, kept (run once: the dialog's rect came back in the tree).
  Other sessions' notes go in `docs/handover/`. Volume balancing (9) was paused by the owner
  after reading only: no code.
  - `docs/handover/server-playback-stability.md` is the server session's note (the 12-11
    lookup fixes, what the logs of 12-13 to 12-19 show, what to do next).
  - Correction to the 12-19 entry ("no song has been asked for since"): on 12-19 eight songs
    joined normally from 14:41 to 14:53 UTC with the new cookies, and the owner confirmed a
    song played. From 15:09 `visionos` was refused again, the CDN refused the cookie way's
    addresses twice in a row, and four downloads failed by 15:12 ("Không tải được âm thanh từ
    YouTube"), read again in the live log on 12-20. Fresh cookies make the cookie way answer;
    they do not make its addresses play. The server's next step is in that note, section 6:
    fall back to the video file when the CDN refuses every address that fits.
- 2026-12-20 — **Server playback after CDN refusals** (`apps/server/src/stream/`).
  Railway logs since 12-19 14:30 UTC showed eight working joins, 22 refusals
  (all `issued_apart=false`) and four failed downloads. The resolver now keeps
  the alternate file seen before a match. The download uses it after two CDN
  refusals and carries the three-attempt limit through cache reopens and the
  switch of files. A pending lookup also survives the cache's idle timeout.
  - An isolated local run exposed a second failure. With the network unavailable
    rustypipe 0.11.4 panics fetching visitor data, leaving the stream waiting
    for 30 seconds. The quick lookup now catches this and tries the whole file.
  - Signed-in local HTTP test with an isolated database, a stand-in for yt-dlp
    and a loopback CDN. After the panic and two 403s, the alternate MP4 came
    through intact (42,619 bytes). FFmpeg decoded all four seconds of generated
    audio. A seek returned the requested 1,000 bytes from disk with HTTP 206.
    The mid-track switch was tested separately with the scripted Rust resolver.
  - `npm run check` passed with 372 web, 5 Express and 262 Rust tests, including
    six new stream tests. The server also built with `cargo build`.
  - No push or deployment. Playback to the end against Railway and real YouTube,
    including player recovery on a change of encoding, remains unverified.
- 2026-12-20 — **Volume normalization, web recovery and Windows 0.3.0**.
  - `stream/loudness.rs` scans completed files with FFmpeg in the background.
    A signed-in loopback HTTP test returned −7.3 dB for generated AAC in MP4.
    Checked null, 400 and 401 responses and a seek after two simulated CDN
    refusals. The same FFmpeg command measured Opus in WebM.
  - `player/loudness.ts` and `player/loudness.rs` apply corrections without
    moving the slider. Each device remembers up to 2,048 measurements.
    Older offline copies without one stay at the original level.
  - Chrome, Pages-style build on loopback at 375, 1280 and 1920 px. Checked
    dark and light settings, keyboard and click, gradual gain from 0.36 to
    0.18 and back, skipping an unavailable track, stopping after three skips
    and stopping immediately on 401. A room follower never chooses a track.
  - Windows headless playback with generated AAC picked up a delayed −8.4 dB
    result. Toggling saved the preference and replay used the cached gain.
    The owner asked to skip the earlier equalizer report. No equalizer fix claimed.
  - `src/update.rs` checks stable Windows releases at startup and every six
    hours, downloads on a worker and checks size and SHA-256 against GitHub
    and the release notes. The installer runs on exit or an explicit idle
    restart. The exact release note format is in `apps/desktop/README.md`.
    Verified both launch paths in a Rune harness. Desktop fmt, Clippy and
    704 tests passed (4 ignored).
  - `npm run check` passed (377 web, 5 Express, 265 server tests), as did
    the production web build with `/Musify/` and a separate local API origin.
- 2026-12-20 — **Windows 0.3.0 released and installed, web and server deployed**.
  Pushed `3669c1d` and `2e94ad7` to `origin/main`. GitHub Check and Pages passed.
  Verified the public Pages bundles include the new setting, Railway origin
  and loudness request. Railway had not started a deployment after the push,
  so the release commit was deployed explicitly (`f33d2c1f`). The server reports
  healthy, its homepage returned 200 and the loudness gate returned 401.
  Startup showed migration 2 and all three yt-dlp ways. No live song had
  exercised the new path by 04:15 UTC.
  - [windows-v0.3.0](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.3.0)
    at `2e94ad7`, marked latest. The anonymous download (14,861,288 bytes),
    GitHub asset digest and Vietnamese release notes matched the local build
    (`6A39DC2C…E831`). Installed over 0.2.3 with the silent restart option.
    The installed executable matched the dist build, Windows lists 0.3.0,
    and the relaunched app logged `update check: current`.
- 2026-12-20 — **Queued two player improvements at the owner's request**
  (Next up 8 and 9). The equalizer dialog should also offer volume normalization,
  and the background effects need a more consistent icon and clearer visual
  differences. Both are deferred. No app changes.
- 2026-12-21 — **Production playback remains intermittent**. On Dec 20 both
  unsigned methods hit YouTube's sign-in check for `y2ey0IfnkSE`. Railway's
  Dec 21 startup found a signed-out cookie file. A temporary copy of the
  original export also triggered yt-dlp's invalid-cookie warning. At 13:25 UTC
  unsigned requests from Railway returned 64 KiB each for that track (MP4
  fallback) and `dQw4w9WgXcQ` (audio). Signed-in Musify playback remains
  unverified. Renew the throwaway session per DEPLOY.md. No deployment or
  configuration changes.
- 2026-12-21 — **Aurora playback investigation**. The original remote was
  unavailable. Local `upstream/main` at `a5b9073` documents recurring cookie
  exports on cloud hosts (README, lines 213–244). Its yt-dlp worker races
  clients. Its stream route selects an external API only when yt-dlp is absent.
  On Railway for `y2ey0IfnkSE`, unsigned direct HTTP probes returned 64 KiB
  of WebM audio via both current clients. Aurora's web_embedded got 403, tv
  and web_safari gave no direct URL and android_vr gave MP4 video. These
  samples exclude HLS and do not establish reliability during a block.
  Local unsigned visionos fetched Opus samples for that song and
  `dQw4w9WgXcQ`. For a trial, keep Railway auth and cache, use an optional
  private audio worker on an always-on owner machine for cache misses and
  fetch the bytes there too. Measure complete plays during outages before
  relying on it. No worker provisioned or production settings changed.
- 2026-12-21 — **Windows on-device playback**. The owner chose local resolution
  for Windows only. After saved files, production playback tries a separately
  installed yt-dlp for AAC, then Railway. The CDN gets no Musify token. Failed
  reads reopen from the server at the current position. See apps/desktop/README.md.
  Web playback and Railway cookies are unchanged. Desktop Clippy and 705 tests
  passed (5 ignored). Ran the muted device test separately. A first live attempt
  timed out, then two runs played and sought with the server unreachable.
  An invalid ID exercised fallback against a local HTTP fixture. A live Railway
  handoff during a track and playback through a full song remain unverified.
- 2026-12-21 — **Windows 0.3.1 packaged locally**. Setup now installs the
  standalone yt-dlp 2026.11.23 beside Musify with its source and notices.
  Packaging verifies pinned SHA-256 digests. Windows uses only the adjacent
  helper with plugins and JS runtimes disabled. An isolated Inno test build
  with the test executable and only Windows system directories on PATH passed
  muted live playback, seeking and local HTTP fallback. Desktop fmt, Clippy,
  705 tests (5 ignored) and npm run check passed. The dist installer is
  41.9 MiB, SHA-256 E386AA7D54CFE852A6824CAE423476BA5DCBC9FD91D82CED317708C1E3881453.
  No in-place upgrade, publication or web changes.
- 2026-12-21 — **Windows 0.3.1 published and installed**. Pushed main to
  `c7db615` and published [windows-v0.3.1](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.3.1)
  as latest. The anonymous download (43,986,315 bytes), GitHub digest and
  updater checksum in the notes matched the dist installer. The owner's
  installed 0.3.0 downloaded and verified it on startup, then installed on
  normal exit. Both installed executables matched dist. Windows reports 0.3.1
  and the relaunched app logged `update check: current`. Older versions before
  0.3.0 require manual installation. No web or server release.
- 2027-01-01 — **Playback diagnosis**. Windows 0.3.1 and Railway logs agree.
  On Dec 31 at 14:01 UTC YouTube challenged both unsigned clients and the
  fallback returned 503. Railway still reported signed-out YouTube cookies
  on Jan 1. At 08:59 UTC the stream returned 401 before any recorded Musify
  session restore. The next launch restored the account at 09:01 UTC, with
  no subsequent stream request observed. Playback after restore and the
  cause of the device fallback remain unverified. Health and npm run check
  passed. No service or credential changes.
- 2027-01-01 — **Windows fallback investigation**. The installed 0.3.1
  helper selected HTTPS AAC 140 without cookies in 3.7 s for the Dec 31
  failing ID (metadata simulation only). A device open succeeded between
  two 503s. audio/device.rs discards stderr and limits lookup to 7 s.
  audio/engine.rs discards direct open errors before trying Railway.
  The original local failure cannot be recovered from playback.log.
  No audio fetched, code changed or new build tested.
- 2027-01-01 — **Windows 0.3.2 installed locally**. Retry lookup and media
  open on device (visionOS, then android_vr plus visionOS, ten seconds per
  lookup). Prefer HTTPS AAC-LC and allow a larger format 18 MP4 as fallback.
  Refresh interrupted streams locally twice before reserving the final
  recovery for Railway. Log failed stages without raw URLs. Both formats
  appeared in metadata simulations for the reported track. Muted loopback
  tests with generated noise in M4A and MP4 each forced lookup failure and
  stream cancellation, then resumed at 250 s with an unreachable fallback.
  Desktop fmt, Clippy, 706 tests (6 ignored) and npm run check passed.
  Built with the release profile, installed and verified both EXE hashes.
  No public release, server change or full live playback verification.
- 2027-01-01 — **Windows 0.3.2 published**. Pushed main to f945ce2 and
  published [windows-v0.3.2](https://github.com/huuunleashed/Musify/releases/tag/windows-v0.3.2)
  as latest using the same release-profile installer installed locally.
  Verified the tag, anonymous download (45,271,210 bytes), GitHub digest and
  updater checksum against the build. No automatic upgrade test this time.
