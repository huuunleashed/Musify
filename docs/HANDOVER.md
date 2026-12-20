# Handover, 2026-12-20

The owner is ending their Claude plan and will continue with another coding agent (Codex,
OpenCode or similar). This file is what that agent needs on its first day: where things stand,
what is open and how far each open item got, and what was only in the previous agent's head or
its private memory. Nothing here needs Claude.

It is a snapshot. `docs/STATUS.md` stays the source of truth and is the file to keep current;
when this file and STATUS disagree, STATUS is newer.

## Read in this order

1. `AGENTS.md`: layout, commands, the working agreement, the skills index. Codex and OpenCode
   read it by themselves. `CLAUDE.md` only points at it.
2. This file.
3. `docs/STATUS.md`: "Next up" is the queue, "Not verified yet" is the debt, "Log" is the
   history (newest at the bottom).
4. `.agents/skills/<name>/SKILL.md` for the task at hand. They are plain Markdown playbooks,
   not tied to any tool.
5. `apps/desktop/README.md` before touching the Windows client, `docs/DEPLOY.md` before touching
   the live server.

Other sessions' notes are in `docs/handover/`.

## Where things stand

- Branch `main` equals `origin/main` (`huuunleashed/Musify`). The working tree was clean when
  this was written, and there are no other branches or worktrees with work in them
  (`archive/aurora-history` is the pre-release history, local only, read-only).
- Web app: live on GitHub Pages, deployed by `pages.yml` on every push to `main`.
- Server: live on Railway. It deploys from `main`, but only when a push changes what the
  container is built from (the push of the Windows client 0.2.3 built nothing).
- Windows client: 0.2.3, released on GitHub as `windows-v0.2.3` and installed on the owner's PC.
- Songs played again on 2026-12-19 after the owner renewed the server's YouTube cookies
  (eight in a row from 14:41 UTC), and four failed again from 15:09 the same day. Playback on
  the live server is not dependable; see the next section.

## The one thing that keeps breaking

YouTube refuses the Railway server's address ("Sign in to confirm you're not a bot"). The
server gets audio only while the cookies of a signed-in YouTube session are set
(`YTDLP_COOKIES_TXT` on Railway; steps in `docs/DEPLOY.md`, "YouTube cookies"). YouTube ends
those sessions: the cookies set on 12-11 were signed out by 12-12, those of 12-17 were refused
by 12-19, new ones were set on 12-19.

- Symptom for the listener: no song starts. Since 0.2.3 the Windows client says so in a few
  seconds with the server's reason. How the web player shows it was not looked at.
- How to tell: the server's start log says "YouTube cookies: in use." and lists three ways
  (`visionos; web_music; web_music,web_creator with cookies`) when the cookies are a signed-in
  session, and "not a signed-in session" when they are not. Lookups log `yt-dlp was refused`.
- Only the owner can fix it (new cookies, then a redeploy). An agent can only diagnose it.
- New cookies are not enough by themselves: on 12-19 the cookie way answered, and YouTube's
  CDN then refused its addresses. `docs/handover/server-playback-stability.md` has the
  evidence and the code change that would help most (section 6: fall back to the 360p video
  file when the CDN refuses every address that fits). It is the highest-value server work.
- A lasting fix for the refusals themselves is not designed. Ideas that were tried and failed
  are in STATUS (Cloudflare WARP carries no data from Railway; free 0.1-CPU hosts are too slow
  for yt-dlp). `docs/DEPLOY.md` lists a home server behind a tunnel, or a proxy.

Reading the live server's logs needs the owner's Railway account: `railway logs --service
musify` with the Railway CLI after `railway login`. Project `musify`, service `musify`,
environment `production`.

## The queue

The numbers are STATUS's "Next up". Items 1 to 7 are older and described there. These four are
the owner's latest, in the order they asked.

### 9. "Âm lượng cân bằng": even volume between songs (not started)

The owner hears some songs louder than others and wants them evened out, in the web app and
the Windows client both. Only reading was done; no code exists.

What the reading found:
- The server has no way to measure loudness today. Its container (`Dockerfile`) has no ffmpeg.
  The dev PC has ffmpeg and ffprobe on `PATH`.
- The server keeps each song's file in its audio cache (`apps/server/src/stream/cache.rs`,
  keyed by quality, container and video id; a `Meta` per entry). `routes/stream.rs` already
  sends a per-track header (`x-musify-duration`), which is where a loudness value could travel.
- The Windows client decodes the audio itself and already has a gain stage
  (`apps/desktop/src/audio/filter.rs`: `Mix`, `Chain`, the equalizer's preamp).
- The web player has an audio graph only while the equalizer needs one
  (`apps/web/src/player/audioGraph.ts`), because of Safari and iOS. Volume is `volume.ts`.

The plan that was forming, not a decision:
1. Server: add ffmpeg to the container, measure a song's integrated loudness (EBU R128,
   `ffmpeg -af ebur128` or `loudnorm` in measure mode) once its file is complete, store it per
   video id in SQLite, and serve it (a header on the stream, and in `/api/resolve`).
2. Both clients: a setting, on by default, that turns the value into a gain towards one target
   (about -14 LUFS), never boosting into clipping. A song's first play has no value until its
   download finishes, so the gain has to arrive late and move slowly, or apply from the second
   play.
3. Alternative that needs no ffmpeg: YouTube's own `loudnessDb` in the player response. The
   server's innertube path is the one YouTube refuses most, so it was not relied on.

Open questions for the owner: none asked yet. Record the design in STATUS before building.

### 10. Equalizer button in the player shows nothing (Windows client, not reproduced)

The owner: "Currently the equalizer doesn't seem to work on desktop app. Upon clicking, nothing
shows up", and, asked which button: "In the player" (the sliders icon at the top of the Now
Playing sheet; "Mở bộ chỉnh âm" in Settings opens the same dialog).

Ruled out, all on a debug build against the local server:
- The dialog opens when the button is tapped in headless runs at 1280x820, 1536x816, 1024x640
  and the owner's own 2560x1408 at scale 1.
- It opens with the owner's `settings.json` and `equalizer.json` copied in.
- The button is not covered for the system: Windows' hit test at its position answers "client",
  not "caption", although it lies inside the sheet's window-drag band (`np-drag-band`).

Not tested:
- A real mouse click in a real window. Clicks posted with `PostMessage` are ignored by Rune
  (even on the pause button), so that test proved nothing. A real test needs the real cursor.
- The release build (the installed one). Release builds carry no headless tooling.

Clues:
- The owner's `%APPDATA%\Musify\equalizer.json` was written on 2026-12-18 21:13 local, so
  something in the equalizer changed that evening: either the dialog did open once, or it was
  the Settings door.
- A headless tap by key goes to the element's centre through the normal hit test, so if it is
  a hit-testing fault it is one that only a real pointer shows (hover state, the drag band
  taking the press first, a double press).

Asked of the owner, not yet answered:
1. On clicking the sliders icon, does anything change at all (a dimmed background, a flicker)?
2. Do the icons beside it work (the moon for the sleep timer, the sparkle for the backdrop)?
3. Does "Mở bộ chỉnh âm" in Settings open it?

Code: `apps/desktop/src/views/equalizer.rs` (`button`, `dialog`), `views/now_playing.rs` (the
top row and the drag band), `views/mod.rs` (where the dialog is added to the window).

### 11. In-app updater for the Windows client (not started)

The owner: "Add to queue the In-app updater", and on whether it should ask first: "Update by
itself." The app should find a newer release and install it without the owner downloading
anything.

What exists to build on: releases are GitHub releases tagged `windows-v<version>` on
`huuunleashed/Musify` with one asset, `Musify-Setup-<version>.exe`; each release's notes end
with the installer's SHA-256; the installer (Inno Setup) installs per user without admin,
closes a running Musify and replaces it in place, and runs silently with `/VERYSILENT
/SUPPRESSMSGBOXES /NORESTART`. A silent install does not start the app again, so the updater
has to. The installer is not signed, so the hash check matters.

### 8. The web player stops when a song cannot play (not started)

The Windows client passes over a song that cannot play (at most three in a row) since 0.2.2;
the web player stops. With the parity rule in `AGENTS.md` this is now a gap to close.

## Windows client releases, as done three times

1. Bump the version in five places together: `apps/desktop/Cargo.toml` (and the
   `musify-desktop` entry in `Cargo.lock`), `assets/musify.rc`, `assets/musify.manifest`,
   `installer/musify.iss`, `scripts/package.ps1`.
2. `apps/desktop/scripts/package.ps1` (PowerShell). It builds the `dist` profile and the
   installer into `apps/desktop/installer/output/` and prints the SHA-256. About nine minutes;
   almost all of it is the final link-time optimisation of one crate, which is normal.
3. `npm run check`, commit, push to `origin main` (only when the owner asks).
4. `gh release create windows-v<version> <installer> --repo huuunleashed/Musify --target
   <commit> --title "Musify cho Windows <version>" --notes-file <notes> --latest`. Always pass
   `--repo`: in this checkout `gh` otherwise resolves to Aurora's repository.
5. Notes: Vietnamese, for someone who has never seen Musify. A short "Mới trong <version>" on
   top, then the standing text (copy the previous release's body and change the version and
   the hash). No project-internal wording.
6. Download the asset anonymously and compare its hash with the build's.
7. On the owner's PC, when asked: run the installer with `/VERYSILENT /SUPPRESSMSGBOXES
   /NORESTART`, check that `%LOCALAPPDATA%\Programs\Musify\musify.exe` has the build's hash,
   start it, and see "Musify <version> started" in `%LOCALAPPDATA%\Musify\playback.log`.

## Testing the Windows client without a window

`apps/desktop/scripts/headless-signed-in.sh` signs a debug build in as the local QA listener,
plays a song, runs taps you give by element key, and saves a picture and the element tree. Its
header has the commands. What it knows that cost time to learn:

- Typed text is played a key at a time. An Enter sent half a second after a `type` event cuts
  the text short; leave four seconds.
- A headless run does not keep its sign-in for the next run: sign in every time.
- Headless runs default to scale 2. The owner's screen is 2560x1440 at scale 1 (`SCALE=1`).
- On this PC `localhost` resolves to `::1` first and the local server listens on IPv4 only:
  `curl http://localhost:4000` takes two seconds to fall back. Use `127.0.0.1` in scripts.
- `audio/stall_tests.rs` is run by hand and plays real music on the speakers.
- After a report of stutter or a song not playing, read `%LOCALAPPDATA%\Musify\playback.log`
  first, then the server's log for the same minutes.

## Rules from the owner that were not all written down

Most are in `AGENTS.md` ("Working agreement"). These lived in the previous agent's notes:

- Ask nothing that can be decided; decide, write the decision in STATUS, go on. Big batches,
  checks at milestones, and a critical review of your own work before calling it done.
- Install the tooling the work needs without asking; say what was installed.
- Push only when asked, only to `origin`. The remote `upstream` is Aurora's repository
  (Izzy1504/aurora-music); its push address is disabled on purpose. Never push there.
- Commits carry no "co-authored by" or tool attribution lines. The repository's git
  `user.email` is the owner's GitHub no-reply address so their private address stays out of
  public history; leave it.
- Sub-agents: the owner did not want them, except for the Windows client, and there at most
  two at a time.
- Layout: on a desktop screen content fills the width in columns. No narrow text caps
  (`max-w-*`) on content; empty space beside the content at 1920 px is a bug. The glass
  follows the clarity setting all the way: at 100 % there is almost no blur. (Also in the
  `design-language` and `liquid-glass` skills.)
- Release notes and anything else a stranger reads: for newcomers, in Vietnamese. The owner
  called notes that assumed project knowledge "hơi xàm".
- Do not message Đoàn Minh Khôi (Aurora's author) on the owner's behalf. An earlier
  arrangement to do so was stopped by the owner on 2026-11-28.
- QA accounts' passwords are in `%TEMP%\musify-qa-accounts.json`: read them to sign in, never
  print or paste them, and delete any script built from them after use.
  `apps/server/.env` holds the local owner password: never print it.
- The admin page shows other users' email addresses. They are private; do not copy them into
  docs, logs or commits.
- Never sign out in a real window of the Windows client: Credential Manager keeps one session
  per server address, shared by every build on the PC.
- Kill only processes you started, by process id, never by image name: the owner's own Musify
  is usually running.
- A dev build never talks to the live server or to anyone else's service.

## What is tied to Claude and can be ignored

- `CLAUDE.md` (one line, points at `AGENTS.md`) and `.claude/launch.json` (the three local
  servers as launch entries for Claude's preview pane; the same commands are in `AGENTS.md`).
- The previous agent's private memory, outside the repository. Everything in it that still
  matters is in this file or in `AGENTS.md`.
- Notes in the skills about "the desktop app's browser pane" describe Claude's built-in
  browser. With another tool, use any browser; the rest of each skill stands.
