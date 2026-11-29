#!/usr/bin/env bash
# Starts Express (Listen Together rooms), then the Rust server in front of it.
# The front door listens on the port the host hands out (PORT, as Railway, Render
# and Koyeb do), 7860 otherwise; Express stays on a private port in the container.
# If either one stops, the other is stopped too and the container exits, so the
# host starts everything again instead of running half a server.
set -euo pipefail

public_port="${PORT:-7860}"

mkdir -p "$MUSIFY_DATA_DIR" "$XDG_CACHE_HOME" "$DENO_DIR"

if [ -z "${ADMIN_PASSWORD:-}" ]; then
  echo "ADMIN_PASSWORD is not set: the owner account can sign in only with a password stored earlier, if there is one." >&2
fi

# YouTube cookies from a throwaway account (YTDLP_COOKIES_TXT: the contents of a
# Netscape cookies.txt). YouTube refuses many hosting providers' addresses unless
# the request carries a signed-in session. The file lives on the volume because
# yt-dlp writes rotated cookies back into it; it is replaced only when the
# variable changes.
if [ -n "${YTDLP_COOKIES_TXT:-}" ]; then
  secrets="${MUSIFY_SECRETS_DIR:-/data/secrets}"
  mkdir -p "$secrets"
  chmod 700 "$secrets"
  cookie_file="$secrets/youtube-cookies.txt"
  digest=$(printf '%s' "$YTDLP_COOKIES_TXT" | sha256sum | cut -c1-32)
  if [ ! -f "$cookie_file" ] || [ "$(cat "$cookie_file.source" 2>/dev/null)" != "$digest" ]; then
    (umask 077 && printf '%s\n' "$YTDLP_COOKIES_TXT" >"$cookie_file")
    printf '%s' "$digest" >"$cookie_file.source"
  fi
  export YTDLP_COOKIES="$cookie_file"
  # Which players to ask as. With a signed-in session yt-dlp skips visionOS (it
  # takes no cookies); tv_samsung's files stop after a minute and the web
  # clients have no plain addresses. web_music and web_creator, with a PO token
  # (below), were served to the end (Railway, 2026-11-29). YTDLP_COOKIE_CLIENTS
  # overrides it.
  export YTDLP_PLAYER_CLIENTS="${YTDLP_COOKIE_CLIENTS:-web_music,web_creator}"
  # Only a signed-in session gets past YouTube's bot check. An export taken
  # before signing in, or from the wrong place, lacks these and is no help
  # (2026-11-29: the live cookies had only the third-party copies).
  if grep -qE $'\t(SID|__Secure-1PSID|LOGIN_INFO)\t' "$cookie_file"; then
    echo "YouTube cookies: in use." >&2
  else
    echo "YouTube cookies: in use, but not a signed-in session (no SID, __Secure-1PSID or LOGIN_INFO). Export them again while signed in to YouTube." >&2
  fi
fi

# Cloudflare WARP (MUSIFY_WARP=1): YouTube refuses many hosting providers'
# addresses but not WARP's. The front door's outbound HTTPS and yt-dlp go through a
# local proxy into WARP, so a track is resolved and downloaded from one address.
# The device registration is kept under /data so a restart reuses it. If WARP
# cannot start, the server runs without it: everything but audio still works.
warp_pid=""
warp_proxy=""
start_warp() {
  local dir="${MUSIFY_WARP_DIR:-/data/warp}"
  mkdir -p "$dir"
  (
    cd "$dir"
    if [ ! -f wgcf-account.toml ]; then wgcf register --accept-tos >/dev/null; fi
    wgcf generate >/dev/null
  ) || return 1
  # The endpoint's name also resolves to IPv6, which hosts such as Railway cannot
  # reach; dial its IPv4 address. A smaller MTU helps on networks that drop large
  # tunnelled packets.
  sed -i \
    -e "s/^Endpoint = .*/Endpoint = ${MUSIFY_WARP_ENDPOINT:-162.159.192.1:2408}/" \
    -e "s/^MTU = .*/MTU = ${MUSIFY_WARP_MTU:-1280}/" \
    "$dir/wgcf-profile.conf"
  cat >"$dir/wireproxy.conf" <<EOF
WGConfig = $dir/wgcf-profile.conf

[http]
BindAddress = 127.0.0.1:40080
EOF
  local quiet="--silent"
  if [ "${MUSIFY_WARP_DEBUG:-}" = "1" ]; then quiet=""; fi
  wireproxy $quiet --config "$dir/wireproxy.conf" --info 127.0.0.1:40081 &
  warp_pid=$!
  # Only a request that comes back through the tunnel proves it works.
  local trace=""
  for _ in $(seq 1 3); do
    if trace=$(curl -fsS -m 10 -x http://127.0.0.1:40080 https://www.cloudflare.com/cdn-cgi/trace 2>&1); then
      echo "WARP: $(printf '%s\n' "$trace" | grep -E '^(warp|colo)=' | tr '\n' ' ')" >&2
      warp_proxy="http://127.0.0.1:40080"
      return 0
    fi
    sleep 2
  done
  echo "WARP: no answer through the tunnel (${trace:-nothing})." >&2
  kill "$warp_pid" 2>/dev/null || true
  warp_pid=""
  return 1
}
if [ "${MUSIFY_WARP:-}" = "1" ]; then
  if start_warp; then
    echo "WARP: outbound traffic goes through Cloudflare WARP." >&2
  else
    echo "WARP could not start; going out directly." >&2
  fi
fi

# The proof-of-origin token provider (bgutil, built into the image), on the
# loopback only. Signed in, YouTube hands whole-file addresses only to players
# that show such a token (Railway, 2026-11-29: with a signed-in session, visionOS
# was skipped, the web clients were refused without one and the TV clients' files
# stopped after a minute). yt-dlp asks it through POT_PROVIDER_URL. It is not
# watched: if it stops, audio falls back to what works without tokens.
pot_pid=""
if [ -z "${POT_PROVIDER_URL:-}" ] && [ -f /opt/pot/build/main.js ]; then
  # Quiet: its log prints the tokens it makes.
  node /opt/pot/build/main.js --port 4416 >/dev/null 2>&1 &
  pot_pid=$!
  export POT_PROVIDER_URL="http://127.0.0.1:4416"
  echo "PO tokens: bgutil on 127.0.0.1:4416." >&2
fi

PORT=4001 HOST=127.0.0.1 node /app/backend/src/index.js &
express=$!
if [ -n "$warp_proxy" ]; then
  HTTPS_PROXY="$warp_proxy" NO_PROXY="localhost,127.0.0.1" YTDLP_PROXY="$warp_proxy" \
    MUSIFY_HOST=0.0.0.0 MUSIFY_PORT="$public_port" musify-server &
else
  MUSIFY_HOST=0.0.0.0 MUSIFY_PORT="$public_port" musify-server &
fi
front=$!

watched=("$express" "$front")
if [ -n "$warp_pid" ]; then watched+=("$warp_pid"); fi
others=()
if [ -n "$pot_pid" ]; then others+=("$pot_pid"); fi
trap 'kill "${watched[@]}" "${others[@]}" 2>/dev/null || true' TERM INT
wait -n "${watched[@]}"
status=$?
kill "${watched[@]}" "${others[@]}" 2>/dev/null || true
exit "$status"
