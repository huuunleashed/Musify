# Deploying Musify

| Piece | Host | Address |
| --- | --- | --- |
| Web app | GitHub Pages (free) | <https://huuunleashed.github.io/Musify/> |
| Server (Rust, Express, yt-dlp) and a second copy of the web app | Railway, Hobby plan (billed by use) | <https://musify-production-2d2d094d.up.railway.app> |

Both deploy themselves from `main`: GitHub Actions publishes the web app, and Railway
rebuilds the server when a push touches what the image is built from.

The Pages site talks to the server across sites. The server's own address also serves
the whole app, which is the better address for browsers that block third-party
cookies (see [Limits](#limits)).

## Why Railway

Checked in November 2026:

- **Hugging Face** Docker Spaces need a paid plan now; free accounts get static
  Spaces only.
- **Render** and **Koyeb** free instances have 512 MB and 0.1 CPU. The image fits
  in the memory (380 MB at peak), but at 0.1 CPU yt-dlp needs about 60 s to resolve
  a song and the server gives it 25 s, so every song stops after its first minute.
  Measured with `docker run --cpus=0.1 --memory=512m`.
- **Railway** gives the container real CPU and a disk. It bills by use; the service
  sleeps when nobody is using it, which keeps the bill small.

## 1. The web app on GitHub Pages

1. **Settings → Pages → Build and deployment → Source: GitHub Actions.**
2. A repository variable, **Settings → Secrets and variables → Actions → Variables**:
   `SERVER_ORIGIN` = the server's address, with no trailing slash and no `/api`.

   ```sh
   gh variable set SERVER_ORIGIN --body "https://<your-service>.up.railway.app"
   ```

3. **Actions → Web app on GitHub Pages → Run workflow**, or push to `main`.

The workflow (`.github/workflows/pages.yml`) builds with `VITE_BASE=/<repository>/`
so every path sits under the repository's name, and `VITE_SERVER_ORIGIN` from the
variable. It copies `index.html` to `404.html` so a reload on any page of the app
still opens the app. The address is baked into the build: after changing
`SERVER_ORIGIN`, run the workflow again.

## 2. The server on Railway

How the live service is set up (project `musify`, service `musify`, environment
`production`):

| Setting | Value | Why |
| --- | --- | --- |
| Source | GitHub `huuunleashed/Musify`, branch `main` | Redeploys on push once Railway's GitHub app can see the repository (below); until then, `railway redeploy --service musify --from-source --yes` deploys the latest commit. |
| Watch paths | `apps/server/**`, `apps/web/**`, `backend/**`, `deploy/**`, `Dockerfile`, `.dockerignore`, `package.json`, `package-lock.json` | A docs-only push does not rebuild. Railway seems to judge a push by its newest commit alone: on 2026-12-11 a push of 24 commits whose last touched only `apps/desktop` deployed nothing, server changes and all. After such a push, run `railway redeploy --service musify --from-source --yes`. |
| Builder | `Dockerfile` | |
| Region | Singapore (`asia-southeast1-eqsg3a`), one replica | Closest to Vietnam. A volume allows only one replica. |
| Health check | `/api/health`, 300 s | A new deployment takes over only once the server answers. |
| Sleep when idle | On | Costs almost nothing while unused; the first visit after a quiet spell waits a few seconds while it starts. |
| Volume | 5 GB, mounted at `/data`, in the same region | The database and the audio cache survive restarts and deploys. |
| Domain | the generated `*.up.railway.app` address | |

Service variables:

| Variable | Value |
| --- | --- |
| `ADMIN_PASSWORD` | The owner account's password. Set by the owner; sign in on the admin page with the name `admin` (or `ADMIN_USERNAME`). |
| `RAILWAY_RUN_UID` | `0`. Railway mounts the volume as root and the image runs as user 1000 otherwise. |
| `MUSIFY_WARP` | Not set. WARP would get past YouTube's refusal, but it carries no traffic from Railway (see [Limits](#limits)). |
| `YTDLP_COOKIES_TXT` | The contents of a `cookies.txt` from a throwaway YouTube account, so YouTube lets the server fetch audio (see below). |
| `SMTP_USER`, `SMTP_PASS` | Optional. A mailbox that sends password reset codes (see [Settings](#settings)). Without them the app does not offer password reset. |
| `CORS_ORIGIN` | Only when the Pages site is not `https://huuunleashed.github.io`. |

`ADMIN_SESSION_SECRET` is no longer read: the key that signs sessions is kept in
the database. Delete the variable if it is still there.

### YouTube cookies

YouTube refuses Railway's address unless the request carries a signed-in session.
Use a **throwaway** Google account, never your own: YouTube may flag it.

1. Create the account. Open a **private window**, sign in to youtube.com with it,
   then open <https://www.youtube.com/robots.txt> in the same tab.
2. Export the cookies for youtube.com in Netscape format, for example with the
   "Get cookies.txt LOCALLY" browser extension (allowed in private windows), and
   save them as `cookies.txt`. Use **Export** on the youtube.com tab, not "Export
   All Cookies": that one writes every site's sign-ins (thousands of cookies, about
   1 MB), which must not go to the server and does not fit in a variable anyway.
   The right file is a few KB, all youtube.com, and it must hold the signed-in
   session: lines named `SID`, `__Secure-1PSID` and `LOGIN_INFO`. Without them
   YouTube treats the server as signed out (`LOGGED_IN: false`) and the bot check
   comes back; the start log then says "not a signed-in session". The first live
   export (2026-11-29) had only the third-party copies (`__Secure-3PSID`…): songs
   played for an hour, then YouTube asked the server to sign in.
3. **Close the private window** without signing out, so the browser never touches
   that session again (YouTube rotates cookies in an open session).
4. Store the file on Railway and delete the local copy (PowerShell):

   ```powershell
   Get-Content .\cookies.txt -Raw | railway variable set YTDLP_COOKIES_TXT --stdin --service musify; Remove-Item .\cookies.txt
   ```

The start script writes the variable to `/data/secrets/youtube-cookies.txt`, which
yt-dlp keeps up to date, and starts the PO token provider that the image carries
(bgutil, on `127.0.0.1:4416`, quiet because its log prints tokens).

The server keeps up to three ways of asking yt-dlp: `visionos` without cookies
(no token needed, under two seconds), `web_music` without cookies but with a PO
token, and `YTDLP_COOKIE_CLIENTS` (default `web_music,web_creator`) with the
cookies. The last only while the cookies are a signed-in session: signed out they
earned nothing (from 2026-12-06 to 12-10 the CDN refused every address that way
gave, at four seconds a try), so the server leaves the way out and says so at
start ("the YouTube cookies are not a signed-in session"). With a signed-in session
yt-dlp skips `visionos` (that client takes no cookies), which is why the cookies go
with the web clients.

Each lookup tries the ways in order until it finds a match. A way moves to the
end of the list for 15 minutes if YouTube refuses it, if it offers only video,
or if the CDN refuses its addresses twice in a row ("yt-dlp way set aside").
Serving an audio-only file restores its place ("yt-dlp way works again").
Every lookup names its way. The server keeps a different file
found before a match, preferring audio alone to the larger 360p video (itag 18).
It uses the alternate if no match is available or the CDN refuses two addresses
in a row. A change of encoding ends the opening with "Nguồn âm thanh đổi giữa
chừng". The web and Windows players can then reopen and seek to the old position.
The Rust quick start cannot use cookies, so on a refusing host songs start
through yt-dlp, in a few seconds instead of under one.

YouTube can end the session behind the cookies: it did within an hour on
2026-11-29, and yt-dlp wrote the signed-out cookies back to the file. The start
log then says "not a signed-in session" and the cookie way stays out until they
are exported again (above).

### The owner's password

Setting a password without it showing on screen or in a shell history (PowerShell):

```powershell
$p = Read-Host "Musify admin password" -AsSecureString; [Net.NetworkCredential]::new('', $p).Password | railway variable set ADMIN_PASSWORD --stdin --service musify
```

While `ADMIN_PASSWORD` is set the owner's password can only be changed here. Without
it the owner keeps the password stored in the database (the one carried over from
Express's first-run screen, if any) and can change it on the account page.

### Setting it up from scratch

With the [Railway CLI](https://docs.railway.com/cli), signed in, from the repository
folder (in Git Bash, prefix commands that take a `/path` argument with
`MSYS_NO_PATHCONV=1`):

```sh
railway init --name musify
railway add --service musify
railway variable set RAILWAY_RUN_UID=0 --service musify --skip-deploys
# Region, health check, sleep, watch paths: one patch (service id from `railway service list --json`).
railway environment edit --json <<'JSON'
{"services":{"<service-id>":{"build":{"builder":"DOCKERFILE","watchPatterns":["apps/server/**","apps/web/**","backend/**","deploy/**","Dockerfile",".dockerignore","package.json","package-lock.json"]},"deploy":{"healthcheckPath":"/api/health","healthcheckTimeout":300,"sleepApplication":true,"multiRegionConfig":{"us-west2":null,"asia-southeast1-eqsg3a":{"numReplicas":1}}}}}}
JSON
# The volume's region is fixed when it is made, so make it in the service's region.
railway api 'mutation($i: VolumeCreateInput!) { volumeCreate(input: $i) { id } }' \
  --variables '{"i":{"projectId":"<project-id>","environmentId":"<environment-id>","serviceId":"<service-id>","mountPath":"/data","region":"asia-southeast1-eqsg3a"}}'
railway environment edit --json <<'JSON'
{"services":{"<service-id>":{"source":{"repo":"<owner>/Musify","branch":"main"}}}}
JSON
railway domain --service musify
```

Pushes deploy only through a deployment trigger, and Railway creates one only for a
repository its GitHub app can see. Give the Railway app access to the repository
(GitHub **Settings → Applications → Railway → Configure → Repository access**),
then either connect the repository in the service's settings on the Railway
dashboard, or create the trigger, waiting for GitHub's checks to pass:

```sh
railway api 'mutation($i: DeploymentTriggerCreateInput!) { deploymentTriggerCreate(input: $i) { id } }' \
  --variables '{"i":{"projectId":"<project-id>","environmentId":"<environment-id>","serviceId":"<service-id>","provider":"github","repository":"<owner>/Musify","branch":"main","checkSuites":true}}'
```

Then set `ADMIN_PASSWORD` as above and point the Pages site at the new address.

Check it: `<address>/api/health` answers `{"ok":true,"status":"healthy","server":"rust",…}`
and the address itself opens the app.

## What runs in the container

FFmpeg measures integrated loudness and true peak in completed cache files.
One scan runs at a time, with a 90-second limit. Results live in
`track_loudness` in SQLite. A missing or failed scan leaves the file playable
at its original level. Check for `loudness unavailable` in the log.

`deploy/start.sh` starts Express on `127.0.0.1:4001` and the Rust server on
`0.0.0.0:$PORT` (7860 when the host sets no `PORT`), and stops the container if
either one exits, so the host restarts it whole.

With `MUSIFY_WARP=1` it first brings up Cloudflare WARP: `wgcf` registers an
anonymous WARP device on the first start (accepting Cloudflare's WARP terms; the
registration is kept in `/data/warp` and reused) and `wireproxy` runs that
WireGuard tunnel in user space as an HTTP proxy on `127.0.0.1:40080`. The Rust
server gets `HTTPS_PROXY` and yt-dlp gets `--proxy` pointing at it, so a track is
resolved and downloaded from the same WARP address; Express and the connection
between the two servers stay direct. If WARP cannot start, the server runs without
it and says so in the log. Both tools are pinned by version and checksum in the
`Dockerfile`. It works from a home connection; from Railway it does not (see
[Limits](#limits)).

Everything the servers write goes under `/data`:

| Path | Holds |
| --- | --- |
| `/data/musify.db` | The database (SQLite): accounts, sessions, plays, announcements, pictures, synced libraries and settings. With `-wal` and `-shm` files beside it while the server runs. |
| `/data/accounts`, `/data/avatars` | Express's old account store and pictures, imported into the database on the first start after the move and then left alone as a backup. |
| `/data/secrets` | The YouTube cookies file, when `YTDLP_COOKIES_TXT` is set. |
| `/data/server` | The Rust server's caches, audio included (`AUDIO_CACHE_MAX_MB`, default 3000 here). |
| `/data/cache`, `/data/deno` | yt-dlp's and Deno's caches. |
| `/data/warp` | The WARP registration and the generated WireGuard and proxy settings. |

## Settings

Environment variables on the service. The image's defaults are in the `Dockerfile`.

| Name | Default | Meaning |
| --- | --- | --- |
| `PORT` | `7860` | Public port. Railway sets it. |
| `ADMIN_PASSWORD` | unset | The owner account's password (see above). |
| `ADMIN_USERNAME` | `admin` | The owner account's name, used to sign in instead of an e-mail address. |
| `MUSIFY_DB_PATH` | `/data/musify.db` | The database file. |
| `ADMIN_DATA_DIR`, `AVATARS_DIR` | `/data/accounts`, `/data/avatars` | Where the import looks for Express's old store. |
| `CORS_ORIGIN` | `https://huuunleashed.github.io` | Sites allowed to call the API with credentials. Localhost is always allowed. |
| `AUDIO_CACHE_MAX_MB` | `3000` | Audio kept on disk; the least recently played tracks go first. Leave room on the volume for the database and yt-dlp's cache: 3000 of Railway's 4.6 GB. |
| `YTDLP_CONCURRENCY` | `4` | yt-dlp lookups at once (1 to 16). Each is a Python process of about 60 MB for five seconds, mostly waiting on YouTube. Work ahead (the next track, downloads) may hold half; the rest are kept for plays. The log's `yt-dlp lookup` lines give `queued_ms`: raise this when it is often above zero for plays (`now=true`). |
| `MUSIFY_TRUSTED_PROXIES` | `1` | Proxies in front of the Rust server whose `X-Forwarded-For` entries are believed. |
| `TRUST_PROXY` | `2` | The same for Express, which sits behind the Rust server too. |
| `MUSIFY_WARP` | unset | `1` routes the server's outbound HTTPS and yt-dlp through Cloudflare WARP. |
| `MUSIFY_WARP_ENDPOINT`, `MUSIFY_WARP_MTU` | `162.159.192.1:2408`, `1280` | The WARP server to dial (IPv4, since many hosts have no IPv6 out) and the tunnel's packet size. |
| `MUSIFY_WARP_DEBUG` | unset | `1` logs wireproxy's own messages, handshakes included. |
| `YTDLP_PLAYER_CLIENTS` | `visionos` | The YouTube client of the first way to ask yt-dlp (without cookies). With Deno present yt-dlp would choose the TV client, whose addresses refuse about half of all requests past the start of a file. |
| `YTDLP_COOKIES_TXT` | unset | A Netscape `cookies.txt`, as text. Written to `/data/secrets` and used by yt-dlp. |
| `YTDLP_COOKIE_CLIENTS` | `web_music,web_creator` | The YouTube clients of the last way, the one that sends the cookies. They need the PO token provider; yt-dlp's own choice with cookies gets addresses the CDN refuses part-way. |
| `YTDLP_COOKIES`, `YTDLP_PROXY`, `POT_PROVIDER_URL` | unset | Passed to yt-dlp when YouTube refuses the server. `YTDLP_COOKIES` is a file path and is set for you from `YTDLP_COOKIES_TXT`; `YTDLP_PROXY` is set for you when WARP is on; `POT_PROVIDER_URL` is set for you to the provider in the image (set it yourself to use another). |
| `SMTP_USER`, `SMTP_PASS` | unset | The mailbox that sends password reset codes. Without both the app does not offer password reset. For Gmail, an app password. |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURE`, `SMTP_FROM` | `smtp.gmail.com`, `465`, TLS from the start on 465, `Musify <SMTP_USER>` | The rest of the mail settings. `SMTP_SECURE=false` uses STARTTLS. |

## Run the image yourself

Any host that runs a container and routes one port works:

```sh
docker build -t musify .
docker run --rm -p 7860:7860 \
  -e ADMIN_PASSWORD=change-me \
  -v musify-data:/data \
  musify
```

Then open <http://localhost:7860>. With the volume, accounts survive a restart.

## Backups

Everything that matters is `/data/musify.db`. A consistent copy, taken while the
server runs, with the SQLite built into the image's Node:

```sh
railway ssh --service musify
# then, inside the container:
node -e "new (require('node:sqlite').DatabaseSync)('/data/musify.db').exec(\"VACUUM INTO '/data/musify-backup.db'\")"
```

(Checked locally against a running server; not yet on Railway.) Or stop the service
and copy the file together with its `-wal` file. The audio
cache and the other folders can be thrown away.

## Reading the logs

A few days of the server's log, and of the requests it answered, as JSON lines (at
most 5000 lines a call; more is refused as "Invalid input"):

```powershell
railway logs --service musify --deployment --since 5d --lines 5000 --json > deploy.jsonl
railway logs --service musify --http --since 5d --lines 5000 --json > http.jsonl
```

What to look for, most telling first:

- `audio download failed` and `cdn refused the whole-file address`: songs that
  stopped part-way. A run of them is YouTube changing something; see which way the
  lookups took (`yt-dlp lookup ... way=`) and whether one was set aside. Each
  refusal says `issued_apart`: `true` means the address was handed to a different
  outgoing address of the server than the quick start's, which would explain a
  refusal (an address serves only the one it was issued to). Compare with
  `audio carried on from the whole-file address`, one line per join that worked.
- `trying alternate file after CDN refusals` marks the final attempt. If
  `restarting audio with another encoding` follows, look for `audio opened from
  the whole-file address` at offset zero on the next request for that track.
  A successful opening alone does not prove that the track played to the end.
- `yt-dlp was refused` (YouTube's reason) and `innertube refuses this server`.
- `yt-dlp lookup` lines: `ms` is the lookup itself (about 2–3 s), `queued_ms` the
  wait for a slot; plays (`now=true`) waiting often means `YTDLP_CONCURRENCY` is low.
- The start lines: whether the cookies are still a signed-in session.
- In the requests: any 5xx. A 499 is the app cancelling its own request (a search
  overtaken by the next keystroke), and "connection refused" upstream errors are
  the proxy waiting for a sleeping container to start.

Lines the start script writes to stderr show as errors on Railway; it keeps
stderr for warnings.

## Limits

- **Cost.** Railway's Hobby plan includes $5 of use a month; this service adds a
  little on top of whatever else the workspace runs. `railway usage --workspace
  <workspace> --json` shows where the money goes.
- **Sleep.** After a quiet spell the service sleeps; the next visitor waits while
  it starts. Rooms live in memory and end when it sleeps or restarts; accounts and
  sessions are in the database and survive.
- **One replica.** The database is a file on the volume, so the service runs as
  one instance. More would need Postgres.
- **YouTube checks Railway's address for bots.** Seen on 2026-11-28 and again on
  2026-11-29 once a second listener joined: both the quick start and yt-dlp get
  "Sign in to confirm you're not a bot". It comes and goes: on 2026-12-03
  `visionos` and `web_music` both worked without cookies. What gets past it when
  it is on: a signed-in cookie export (`YTDLP_COOKIES_TXT`, above) and PO tokens
  from the provider in the image, with the `web_music`/`web_creator` clients. The
  server moves between these by itself (the three ways, above). From 2026-12-05
  `web_music` offers only the 360p video file, PO token or not (most likely
  YouTube's SABR streaming for web clients, which yt-dlp cannot fetch as a file),
  and the cookies had been signed out, so while `visionos` was bot-checked
  (minutes at a time on 2026-12-08 and 12-10) only that video file was left. Tried from a home
  connection on 2026-12-11 with yt-dlp 2026.11.23: `android_vr` and `android` offer
  the same video file and nothing else, `tv` "needs to be reloaded", the other
  clients offered nothing without a JavaScript runtime; none is worth a way. If YouTube changes
  the rule again, the log says so ("yt-dlp was refused" with YouTube's reason, and
  "yt-dlp way set aside"). WARP gets past the refusal from a home connection, but
  from Railway Cloudflare answers the tunnel's handshake and then carries no data
  (tried packet sizes 1100, 1200 and 1280 and ports 2408 and 4500). Other ways,
  should the cookies and tokens stop working: run the server where YouTube accepts
  the address (a PC at home behind a Cloudflare Tunnel) or `YTDLP_PROXY` (a proxy
  YouTube accepts).
- **Third-party cookies.** On the Pages site, staying signed in after a reload needs
  the server's cookie, which is a third-party cookie there. Browsers that block
  those sign you out on reload. The server's own address is first-party and does not
  have this problem.
- **Proxy hops are assumed.** The rate limits trust one proxy in front of the
  container. If the host adds hops, every visitor shares one limit; raise
  `MUSIFY_TRUSTED_PROXIES` and `TRUST_PROXY` to match.
- **Read the host's terms.** A server that streams YouTube audio may not be welcome
  everywhere. This is a personal project; keep it small.

## Forks

Change `CORS_ORIGIN` (service variable or the `Dockerfile` default), the
`SERVER_ORIGIN` repository variable, and the "Try it" link in `README.md`.
