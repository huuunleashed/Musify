#!/usr/bin/env bash
# Starts the Express half of the API, then the Rust front door in front of it.
# The front door listens on the port the host hands out (PORT, as Railway, Render
# and Koyeb do), 7860 otherwise; Express stays on a private port in the container.
# If either one stops, the other is stopped too and the container exits, so the
# host starts everything again instead of running half a server.
set -euo pipefail

public_port="${PORT:-7860}"

mkdir -p "$MUSIFY_DATA_DIR" "$ADMIN_DATA_DIR" "$AVATARS_DIR" "$XDG_CACHE_HOME" "$DENO_DIR"

if [ -z "${ADMIN_PASSWORD:-}" ]; then
  echo "ADMIN_PASSWORD is not set: the admin account cannot sign in until it is." >&2
fi
if [ -z "${ADMIN_SESSION_SECRET:-}" ]; then
  echo "ADMIN_SESSION_SECRET is not set: every restart signs everyone out." >&2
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
  cat >"$dir/wireproxy.conf" <<EOF
WGConfig = $dir/wgcf-profile.conf

[http]
BindAddress = 127.0.0.1:40080
EOF
  wireproxy --silent --config "$dir/wireproxy.conf" --info 127.0.0.1:40081 &
  warp_pid=$!
  for _ in $(seq 1 50); do
    if curl -fs -o /dev/null http://127.0.0.1:40081/readyz; then
      warp_proxy="http://127.0.0.1:40080"
      return 0
    fi
    sleep 0.2
  done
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
trap 'kill "${watched[@]}" 2>/dev/null || true' TERM INT
wait -n "${watched[@]}"
status=$?
kill "${watched[@]}" 2>/dev/null || true
exit "$status"
