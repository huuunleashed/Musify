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

PORT=4001 HOST=127.0.0.1 node /app/backend/src/index.js &
express=$!
MUSIFY_HOST=0.0.0.0 MUSIFY_PORT="$public_port" musify-server &
front=$!

trap 'kill "$express" "$front" 2>/dev/null || true' TERM INT
wait -n "$express" "$front"
status=$?
kill "$express" "$front" 2>/dev/null || true
exit "$status"
