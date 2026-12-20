# Handover: server-side playback stability ("songs stop part-way")

Written 2026-12-20 for whoever continues this without the original session. The work
itself was done on 2026-12-11; everything below was checked against the repository and
the live service on 2026-12-20, and later events are marked as such.

Related reading: `docs/STATUS.md` (log entries 2026-12-11, 2026-12-12, 2026-12-16,
2026-12-19; "Next up" items 1 and 8), `docs/DEPLOY.md` ("YouTube cookies", "Reading the
logs", "Limits", the watch-paths row), `docs/api-contract.md` (`/stream/:id`,
`/resolve/:id`), and the `rust-server` and `verify-changes` skills.

## 1. The request

The owner (2026-12-11): read the logs and make playback significantly more stable, because
listeners reported that music sometimes stops. Scope was the Rust server
(`apps/server`). The players' side was explicitly left for later.

## 2. What the production logs showed (2026-12-06 to 2026-12-11)

Source: Railway project `musify`, service `musify`, environment `production`, deployment
`de8b2013` (commit `5544aae`). Those days are now past Railway's log retention (about 7
days), and the plain-text copy the session made lived in a temporary folder that is gone.
The evidence survives in the commit message of `c4e5ec7`, in `docs/STATUS.md` (entry
2026-12-11), and in the representative lines quoted here (timestamps UTC).

How the server fetches a song (see `apps/server/src/stream/mod.rs`, module comment): it
starts from a "quick" InnerTube address that YouTube's CDN serves only for about the first
65 seconds, and meanwhile asks yt-dlp for a whole-file address. At about 650 to 720 KB (40 s
of audio) it "joins" onto the whole-file address. If no whole-file address can be had, the
song stops after its opening. That is the reported symptom.

What failed:

1. **`visionos` (the first yt-dlp way) was bot-checked for minutes at a time.**
   `2026-12-10T13:22:28 WARN yt-dlp was refused id="-Bew2JaZQp4" way=visionos reason=ERROR:
   [youtube] -Bew2JaZQp4: Sign in to confirm you're not a bot.` The same answer for every
   lookup of three different songs until about 13:26, and again from about 14:00 that day
   (and 2026-12-08 13:18, 2026-12-06 14:20). After a container restart at 13:55 it worked
   again for a few songs.
2. **`web_music` (the PO-token way) offered only the 360p video file (itag 18).**
   `yt-dlp lookup ... way=web_music ... ok=true asked_itag=Some(251) itag=Some(18)
   video=true`, followed by `way set aside ... why="offered only a video file"`.
3. **The cookies were signed out.** Every container start printed `YouTube cookies: in use,
   but not a signed-in session (no SID, __Secure-1PSID or LOGIN_INFO)`. The cookie way's
   lookups succeeded, but the CDN refused every address it gave at the join
   (`cdn refused the whole-file address id="..." offset=671440`).

Four things in the server made this worse:

- **One CDN refusal set a way aside for 15 minutes, and with all three aside a lookup tried
  only the first.** On 2026-12-10 at 13:11 one song's join was refused on all three ways in
  a row (`cdn refused ... offset=694720` three times, three `way set aside` lines), then a
  fourth, fresh `visionos` address was served at once. From then until 13:26 every way was
  "aside", so each lookup tried only `visionos`, which was bot-checked: no failover at all.
  The same "three refusals, then a fresh address works" pattern appears on 12-08 at 13:05
  (two songs) and 12-10 at 13:55.
- **A failed lookup ended its download.** `Lookup::Failed` was kept for the whole download,
  so one bot check meant the song stopped after its opening.
- **Retry storm.** Each browser re-request after a broken stream started a new download,
  with a fresh quick start and a fresh yt-dlp lookup. On 2026-12-10 between 13:24 and 13:26
  two songs (`-Bew2JaZQp4`, `K7mm0bOzTZE`) were looked up about 30 times, which can only
  have prolonged YouTube's refusal.
- **The cookie way cost 3 to 4 s per try and never once produced a served address** while
  the cookies were signed out.

## 3. What this session changed

### Code: commit `c4e5ec7` (2026-12-11), "Server: songs no longer stop for want of a way to ask; failures are not re-asked"

Files: `apps/server/src/stream/{resolver.rs, mod.rs, cache.rs}`,
`apps/server/src/routes/stream.rs`, `docs/DEPLOY.md`, `docs/api-contract.md`,
`docs/STATUS.md`.

- `resolver.rs`
  - `order()` now returns **every** way: those not set aside first (configured order), then
    the set-aside ones, the one whose pause ends soonest first. Before, it added only the
    first set-aside way.
  - `Health` (per way): a CDN refusal sets a way aside only at the **second refusal in a
    row** (`REFUSALS_TO_SET_ASIDE = 2`). A served address resets the count and ends the pause
    early (`AudioResolver::served`, new trait method). A served *video* file does not bring
    back a way that was set aside for offering only video. A YouTube refusal or a video-only
    answer still sets a way aside at once. The pause is still `WAY_PAUSE` = 15 minutes.
  - `signed_in()`: the cookie file must contain a cookie named `SID`, `__Secure-1PSID` or
    `LOGIN_INFO`. Otherwise `YtDlp::detect` drops the cookies, so the cookie way is not
    built, and logs once at start: `yt-dlp: the YouTube cookies are not a signed-in session;
    the way that uses them is left out until they are exported again`.
  - `explain_stderr`: yt-dlp's "This video is unavailable" now counts as unplayable, so it is
    not retried (found in the local test, below).
- `mod.rs` (the download source)
  - `rest()`: up to `ADDRESS_TRIES = 3` whole-file addresses, each from a fresh lookup, with
    pauses of 0.5 s, then 1 s, after a refusal. Before: 2.
  - `whole()`: a lookup that failed with `ResolveError::Temporary` is asked **once more**
    after `LOOKUP_PAUSE = 3 s`, once per download (`Source::asked_again`).
  - New log lines: `audio carried on from the whole-file address` (one per working join,
    with `ms`), and on each refusal `way=Some(n)` and `issued_apart=Some(bool)`. The latter
    is whether the refused address carries a different `ip=` than the quick address, as a
    test of "Railway sends from several outgoing addresses". It logs the boolean only, never
    the IP.
  - The service's own failure memory and `remember_failure` were removed; see `cache.rs`.
- `cache.rs`: `AudioCache` keeps why a download was abandoned for `FAILURE_MEMORY = 20 s`
  (`failure()`). It is written inside `abandon()` before listeners are told, so the
  question that follows a failure always finds it. `StreamService::open` answers with it,
  for failures before or after the first bytes. The exception is "Nguồn âm thanh đổi giữa
  chừng" (two different files at the join): the next download fetches the track from one
  address, so it may start at once.
- `routes/stream.rs`: the two `remember_failure` calls were removed (the cache does it).
- Tests: 10 new unit tests and 5 changed ones (order, strikes, pause, signed-in check,
  three tries, one more lookup, failure memory at the service level, the two-files
  exception, `issued_apart`, the cache's failure memory).

### Docs commits

- `5be581f`: DEPLOY.md's watch-paths gotcha (below) and STATUS update.
- `4d0975d`: STATUS, cookies live.

### Railway and GitHub (2026-12-11)

- Pushed `main` to `origin` (`5544aae..5be581f`) at the owner's request. The push carried 23
  Windows-client commits that had never been pushed (`apps/desktop`). They were checked for
  binaries (only `apps/desktop/assets/musify.ico`) and secrets before the push. CI passed.
- The push deployed nothing (see the watch-paths gotcha below). Deployed with
  `railway redeploy --service musify --from-source --yes`: deployment `cece1b4d` (03:57),
  health 200, start log `ways=visionos; web_music` (cookie way left out, as designed).
- The owner stored a fresh signed-in cookies export in `YTDLP_COOKIES_TXT`. The session only
  checked the file's cookie *names* (youtube.com only, 26 cookies, all three signed-in names
  present) and gave the owner the command. It did not handle the value: its safety rules
  forbid it to enter credentials anywhere. Railway redeployed as `b0321721` (04:07), whose
  start log says `YouTube cookies: in use.` with all three ways. The local file was deleted
  by that command.
- No other Railway setting was touched. `YTDLP_COOKIE_CLIENTS` already existed and was left
  alone.

### Tried and rejected

Other yt-dlp player clients as extra ways, tested from a home connection with yt-dlp
2026.11.23 and no JavaScript runtime:
- `android_vr` and `android` gave only the same itag 18 video file.
- `tv` answered "The page needs to be reloaded".
- `tv_simply`, `web_safari`, `mweb`, `ios`, `web_embedded`, `web_music` and `web` offered
  nothing.

None was added. Production has Deno, so the web clients may behave differently there; that
was not tested.

## 4. Since then (2026-12-12 to 12-19): what changed or was superseded

From `docs/STATUS.md` and the live logs still retained (12-13 to 12-19):

- **The cookies keep expiring.** Signed out about 22 hours after 12-11 (start logs from 12-12
  on say so). Renewed by the owner on 12-17 (deployment `eb4bb975`). By 12-19 all three ways
  answered "Sign in to confirm you're not a bot", the cookie way included. Renewed again on
  12-19 (deployment `0da887d0`, 14:33 UTC, still the live one, commit `e40f4ea`).
- **12-12:** with the cookie way out and `visionos` bot-checked, the video fallback did its
  job: songs stopped at the join with "Nguồn âm thanh đổi giữa chừng" and the web player
  carried on from the video file. The Windows client could not read that file until 0.2.1
  (`0fd1453`). Windows 0.2.2 (`15874ff`) passes over a song that cannot play. Windows 0.2.3
  (`106a3f6`) treats a 503 on the opening request as final.
- **12-16:** 5 of 48 songs waited more than 6 s (longest 15 s) for the whole-file address.
  Every way is now tried and there are more tries, so a bad lookup costs more time. The
  Windows client's stutter itself was a client bug, fixed in 0.2.2.
- **What the new log lines showed (12-13 to 12-19):**
  - 43 joins logged as carried on. 69 CDN refusals, every one at the join, of which 50 were
    the cookie way (`way=Some(2)`), 14 `visionos` and 5 `web_music`. 38 of the 69 refusals
    were followed by a working join of the same song: the "one refusal is chance" rule and
    the extra tries did rescue songs. For example, 2026-12-19 14:52:31, `Ob2W9S0luPM`: a
    `visionos` address was refused, and 2 s later `audio carried on`. Under the old code
    that refusal would have set `visionos` aside for 15 minutes.
  - **All 69 say `issued_apart=Some(false)`.** The "several outgoing addresses" explanation
    is ruled out. (`ipv6EgressEnabled` is false on the service.)
  - 11 downloads failed: 9 with "Không tải được âm thanh từ YouTube…" (the CDN refused every
    address), 2 with "YouTube đang từ chối máy chủ này…".
  - `0` "different files": the video fallback was **never reached** in those days.
- **The gap this exposes** (not fixed; see section 6): after the 12-17 renewal the cookie
  way's lookups succeeded and "fit" (same itag 251), but the CDN refused its addresses at the
  join every time (12-17 13:55, 12-18 14:18 to 14:23, 12-19 15:09 to 15:12). Because an
  answer that fits is always preferred to the video file, the download tried the cookie way
  three times and then failed with "Không tải được âm thanh…" instead of falling back to the
  video.
  - In practice a download makes up to six tries: three inside the join, then three more when
    the audio cache reopens the source after the stream breaks (`fill` in `cache.rs`). Each
    try is a full lookup through the ways in turn; the refusals came 5 to 14 s apart. So such
    a song fails only after about 50 s: on 2026-12-19, `C8aq7OkwaN4` opened at 15:09:13 and
    failed at 15:10:02 after five refusals.
  - The STATUS note "the cookie way rescued every bot check up to 12-11 17:49 UTC" is true
    for the first day only.
- **After the 12-19 renewal (deployment `0da887d0`, 14:33 UTC)**, contrary to the STATUS
  entry of that day ("no song has been asked for since", written before these happened):
  - 14:41 to 14:53: eight songs joined normally.
  - From 15:09: `visionos` was bot-checked again, the cookie way's addresses were refused at
    the join, and four downloads failed (`C8aq7OkwaN4`, `WXEFxu80CoU` twice,
    `D6bD9z24C2I`).
  - So fresh cookies made the cookie way *answer*, but its addresses still did not *play*.
- On 12-18 one song (`k1S15j02LTA`) was looked up about every 10 to 12 s for five minutes
  with `now=true`. The failure memory bounded it to one download at a time, but the
  repeated requests came from the client. The Windows client's 35 s × 3 retries were removed
  in 0.2.3.

## 5. Where things stand

**Finished and verified**
- The four server fixes are in `c4e5ec7`, live since 2026-12-11 (`cece1b4d`, then
  `b0321721`, `eb4bb975`, `0da887d0`). The code on `main` is unchanged since: only
  `apps/server/scripts/room-peer.mjs` was touched later, in `a92917d`.
- Checks at the time passed: Rust 256 tests, fmt, clippy `-D warnings`; web 372; Express 5.
- Local end-to-end test against a separate server (own port, database and cache):
  - Given a signed-out cookies file, it warned and left the cookie way out.
  - Two songs never fetched before played to the last byte through the quick start and the
    join, in about 4 s each, with both joins logged.
  - A video that does not exist was answered after one lookup (3.2 s), then again in 3 ms
    without asking YouTube.
- In production (logs 12-13 to 12-19):
  - The start logs show the cookie way dropped and restored as designed.
  - `yt-dlp way works again` appears (12-14, 12-17, 12-18).
  - 38 of 69 refusals were followed by a working join of the same song.
  - `issued_apart` was false every time.

**Finished but not verified**
- The one-more-lookup path (`LOOKUP_PAUSE`) rescuing a song in production. It is
  unit-tested; the logs do not single it out.
- That a whole song plays to its end on the live server today: joins work while `visionos`
  is not bot-checked, and fail while it is, because of the gap above.

**Started and left**
- Nothing half-written in the code.
- The players' half: "move on to the next song when one cannot play". It is done in the
  Windows client (0.2.2) but **not in the web player** (STATUS "Next up" 8). In
  `apps/web/src/player/store.ts`, `explainFailure` still ends in `status: 'error'` and the
  music stops.

## 6. What to do next (in order)

1. **Fall back to the video file when the CDN refuses every fitting address.** Today
   `Resolvers::whole` (`resolver.rs`) returns the first answer that `fits(itag)`, and
   `Source::rest` (`mod.rs`) gives up with `CDN_UNREACHABLE` after `ADDRESS_TRIES`. One way
   to do it:
   - In `rest()`, after the last refusal of a join, mark the track "slow" (`self.slow`) and
     end with `SOURCE_CHANGED`, so the player's recovery fetches the whole track from one
     address.
   - In `whole()`, treat an answer from a way set aside for CDN refusals like the video
     answer, i.e. a fallback, not a fit.

   The web player and Windows ≥ 0.2.1 both carry on from the video file. Test it with the
   `Scripted` resolver and the fake CDN in `mod.rs`'s tests (`/gone` refuses everything,
   `/other` is a different file). Also bound the total. Today a failing song can take about
   50 s and six lookups, because the cache's reopen runs `rest()` again; skipping the second
   round when the first ended in CDN refusals would halve it.
2. **Web player: move on to the next song when one cannot play** (STATUS Next up 8). The
   Windows client's version in 0.2.2 is the reference.
3. **Cookies:** they last 1 to 2 days on Railway. That is an operations problem, not a code
   one. DEPLOY.md lists the options: a home server behind a Cloudflare Tunnel, or
   `YTDLP_PROXY`. Consider a start-time or periodic alert when the cookies are signed out:
   today it only shows in the start log.
4. Remove or keep the `issued_apart` field. It answered its question (false every time), so
   it could go, or stay as a cheap guard.

## 7. Gotchas for a newcomer

- **Railway deploys only if the newest commit of a push touches the watch paths**
  (`apps/server/**`, `apps/web/**`, `backend/**`, `deploy/**`, `Dockerfile`,
  `.dockerignore`, `package.json`, `package-lock.json`). A push whose last commit is only
  `apps/desktop` or docs builds nothing, even if earlier commits in it change the server.
  Then run `railway redeploy --service musify --from-source --yes`, and confirm `SUCCESS`
  with `railway deployment list --service musify --json`.
- **Changing a Railway variable redeploys** the service (unless `--skip-deploys`).
- **Reading the live log** (needs `railway login`; the repo root is linked to the project):
  - `railway logs --service musify --deployment --lines 5000 --json` reads the newest
    deployment only.
  - For an older one, pass its id: `railway logs <deployment-id> --deployment --lines 5000
    --json`. Ids come from `railway deployment list --service musify --json`.
  - Railway keeps about 7 days. Strip ANSI colour codes before grepping.
  - The lines that matter: `yt-dlp lookup` (way, ms, `ok`, `itag`, `video`),
    `yt-dlp was refused` (YouTube's reason), `cdn refused the whole-file address`,
    `audio carried on from the whole-file address`, `yt-dlp way set aside` /
    `works again`, `audio download failed`, and at start `YouTube cookies: in use` or
    `not a signed-in session`.
  - DEPLOY.md, "Reading the logs", has more.
- **Cookies are a secret.** Never print or paste their values; check a cookies file by
  cookie *names* only. The owner stores them as described in DEPLOY.md ("YouTube cookies").
  A good export is youtube.com only, a few KB, and holds `SID`, `__Secure-1PSID` and
  `LOGIN_INFO`.
- **The 20-second failure memory affects testing.** After a failed attempt, the same track
  answers 503 with the stored reason for 20 s without trying again. Wait, or use another
  track.
- **Local testing without disturbing others:** the dev server on port 4000 may belong to
  another person's session (the Windows client uses it). Run a second copy with its own
  storage:
  ```
  MUSIFY_PORT=4077 MUSIFY_DB_PATH=<scratch>/play.db MUSIFY_DATA_DIR=<scratch>/data <built musify-server>
  ```
  - Build into another target folder (`CARGO_TARGET_DIR=<scratch>/target cargo build
    --manifest-path apps/server/Cargo.toml`) if the running server holds the normal exe:
    Windows refuses to overwrite it ("Access is denied").
  - Check the port is free first. On 12-11, 4010 was held by an unrelated local process,
    and a first test went through it by mistake.
  - Listening needs an account: sign in as the owner with the credentials in
    `apps/server/.env` (never print them), or create throwaway accounts with
    `node apps/server/scripts/qa-accounts.mjs create`.
- **Local yt-dlp is not production yt-dlp:** production has Deno and the bgutil PO-token
  provider, and its address is the one YouTube bot-checks. A bot check cannot be reproduced
  from a home connection.
- **Test pauses:** `REFUSAL_PAUSE` and `LOOKUP_PAUSE` are 5 ms under `cfg!(test)`, so the
  unit tests stay fast. Do not "fix" that.
- `npm run check` (repository root) is what CI runs, and must pass before stopping. It does
  not cover `apps/desktop`.
