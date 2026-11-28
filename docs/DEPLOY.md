# Deploying Musify for free

Two free services, both fed by GitHub Actions on every push to `main`:

| Piece | Host | Address |
| --- | --- | --- |
| Web app | GitHub Pages | `https://<github-user>.github.io/Musify/` |
| Server (Rust, Express, yt-dlp) and a second copy of the web app | Hugging Face Docker Space | `https://<hf-user>-<space>.hf.space` |

The Pages site talks to the Space across sites. The Space also serves the whole app
at its own address, which is the better address for browsers that block third-party
cookies (see [Limits](#limits)).

## 1. The web app on GitHub Pages

1. In the repository: **Settings → Pages → Build and deployment → Source: GitHub
   Actions**.
2. Once the server is up (step 2), add a repository variable: **Settings → Secrets
   and variables → Actions → Variables → New variable**, name `SERVER_ORIGIN`, value
   the Space's address, for example `https://huuunleashed-musify.hf.space`. No
   trailing slash, no `/api`.
3. Run **Actions → Web app on GitHub Pages → Run workflow**, or push to `main`.

The workflow (`.github/workflows/pages.yml`) builds with `VITE_BASE=/<repository>/`
so every path sits under the repository's name, and `VITE_SERVER_ORIGIN` from the
variable. It copies `index.html` to `404.html` so a reload on any page of the app
still opens the app.

Without `SERVER_ORIGIN` the site still deploys, but nothing loads: it looks for the
API on GitHub Pages itself.

## 2. The server on Hugging Face

1. Create a Hugging Face account, then **New Space**: any name (`musify` below),
   **SDK: Docker**, template **Blank**, hardware **CPU basic (free)**, public.
2. In the Space's **Settings → Variables and secrets**, add these **secrets**:

   | Secret | Value |
   | --- | --- |
   | `ADMIN_PASSWORD` | The admin account's password. Sign in as `admin`. |
   | `ADMIN_SESSION_SECRET` | A long random string, for example the output of `openssl rand -hex 32`. Without it every restart signs everyone out. |

   And, only if your Pages site is not `https://huuunleashed.github.io`, this
   **variable**:

   | Variable | Value |
   | --- | --- |
   | `CORS_ORIGIN` | Your Pages origin, for example `https://<github-user>.github.io`. Comma-separated for more than one. |

3. Create a Hugging Face **access token** (**Settings → Access Tokens**): fine-grained,
   with write access to that Space only.
4. In the GitHub repository, store the token and the Space's name:

   ```sh
   gh secret set HF_TOKEN            # paste the token when asked
   gh variable set HF_SPACE --body "<hf-user>/musify"
   ```

5. Run **Actions → Server on Hugging Face → Run workflow**, or push to `main`.

The workflow (`.github/workflows/space.yml`) uploads only what the image is built
from (`Dockerfile`, `apps`, `backend`, `deploy`, the package files) and puts
`deploy/space-README.md` in place as the Space's README, which tells Hugging Face to
build the `Dockerfile` and route port 7860. A build takes ten minutes or more: the Rust
server is compiled in release mode.

Check it: `https://<hf-user>-musify.hf.space/api/health` should answer
`{"ok":true,"status":"healthy","server":"rust",…}`, and the Space's own address
should open the app.

## What runs in the container

`deploy/start.sh` starts Express on `127.0.0.1:4001` and the Rust server on
`0.0.0.0:7860`, and stops the container if either one exits, so the host restarts it
whole. Everything the servers write goes under `/data`:

| Path | Holds |
| --- | --- |
| `/data/accounts` | Accounts, announcements, statistics (Express's JSON store). |
| `/data/avatars` | Profile pictures. |
| `/data/server` | The Rust server's caches, audio included (`AUDIO_CACHE_MAX_MB`, default 1024 here). |
| `/data/cache`, `/data/deno` | yt-dlp's and Deno's caches. |

## Settings

Set as variables (or secrets, for anything private) on the Space. The image's
defaults are in the `Dockerfile`.

| Name | Default | Meaning |
| --- | --- | --- |
| `ADMIN_PASSWORD` | unset | The admin account's password. Required to sign in as admin. |
| `ADMIN_USERNAME` | `admin` | The admin account's name. |
| `ADMIN_SESSION_SECRET` | random per start | Signs sessions. Set it. |
| `CORS_ORIGIN` | `https://huuunleashed.github.io` | Sites allowed to call the API with credentials. Localhost is always allowed. |
| `AUDIO_CACHE_MAX_MB` | `1024` | Audio kept on disk. |
| `MUSIFY_TRUSTED_PROXIES` | `1` | Proxies in front of the Rust server whose `X-Forwarded-For` entries are believed. |
| `TRUST_PROXY` | `2` | The same for Express, which sits behind the Rust server too. |
| `YTDLP_COOKIES`, `YTDLP_PROXY`, `YTDLP_PLAYER_CLIENTS`, `POT_PROVIDER_URL` | unset | Passed to yt-dlp when YouTube refuses the server. |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURE`, `SMTP_USER`, `SMTP_PASS`, `SMTP_FROM` | unset | Email for password reset. Without them, no reset email can be sent. |

## Run the image yourself

The image is not tied to Hugging Face. Any host that runs a container and routes
one port works:

```sh
docker build -t musify .
docker run --rm -p 7860:7860 \
  -e ADMIN_PASSWORD=change-me \
  -e ADMIN_SESSION_SECRET="$(openssl rand -hex 32)" \
  -v musify-data:/data \
  musify
```

Then open <http://localhost:7860>. With the volume, accounts survive a restart.

## Limits

- **No lasting disk on the free tier.** A Space restarts on every deploy and after it
  has slept (free Spaces sleep after two days without visits). Accounts, pictures and
  announcements are lost then; the library is safe, because it lives on each device.
  Hugging Face's paid persistent storage mounts at `/data` and fixes this.
- **YouTube may refuse cloud addresses.** If songs stop playing on the Space but play
  locally, YouTube is blocking the host's address. `YTDLP_COOKIES` (a cookies file
  from a throwaway account), `YTDLP_PROXY` or `POT_PROVIDER_URL` are the ways around
  it.
- **Third-party cookies.** On the Pages site, staying signed in after a reload needs
  the server's cookie, which is a third-party cookie there. Browsers that block those
  sign you out on reload. The Space's own address is first-party and does not have
  this problem.
- **Proxy hops are assumed.** The rate limits trust one proxy in front of the
  container. If Hugging Face adds hops, every visitor shares one limit; raise
  `MUSIFY_TRUSTED_PROXIES` and `TRUST_PROXY` to match.
- **Read the host's terms.** A server that streams YouTube audio may not be welcome
  everywhere. This is a personal project; keep it small.

## Forks

Change three things: `CORS_ORIGIN` (Space variable or the `Dockerfile` default), the
links in `deploy/space-README.md`, and the "Try it" link in `README.md`.
