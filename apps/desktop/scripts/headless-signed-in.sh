#!/usr/bin/env bash
# Drives a debug build of the Windows client without a window: signs in as the local QA
# listener, plays the chart's first song, runs the events you give, then saves a picture and
# the element tree. Git Bash on Windows.
#
#   npm run dev:server                                   # in another terminal
#   node apps/server/scripts/qa-accounts.mjs create      # once; delete when you are done
#   cargo build --manifest-path apps/desktop/Cargo.toml
#   apps/desktop/scripts/headless-signed-in.sh <out-dir> <name> <at-seconds> ['<events json>']
#
# Example, the equalizer opened from the Now Playing sheet (the song plays from t=25):
#   apps/desktop/scripts/headless-signed-in.sh /tmp/eq eq 41 \
#     '[{"t":34,"type":"tap","key":"dock-info","hold":0.03},{"t":37,"type":"tap","key":"np-equalizer","hold":0.03}]'
#
# Writes <out-dir>/<name>.png, <name>.json (the tree: every element's key and rect) and
# run.log. SIZE=1536x816 and SCALE=1 change the window. The run keeps its own APPDATA,
# LOCALAPPDATA and RUNE_DIRS_ROOT under <out-dir>, so the installed app's library is untouched.
# The script file holds the QA password while the app runs and is deleted afterwards.
set -euo pipefail
out=${1:?out dir}; name=${2:?name}; at=${3:?seconds}; extra=${4:-[]}
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out/appdata" "$out/local" "$out/dirs"
trap 'rm -f "$out/script.json"' EXIT
python - "$out/script.json" "$extra" <<'PY'
import json, os, sys
account = json.load(open(os.path.join(os.environ["TEMP"], "musify-qa-accounts.json"), encoding="utf-8"))["listener"]
tap = lambda t, key: {"t": t, "type": "tap", "key": key, "hold": 0.03}
# Typing is played a key at a time: an Enter sent too soon cuts the text short.
events = [
    tap(4, "nav-charts"), tap(9, "charts-play-lead"),
    {"t": 11, "type": "type", "text": account["email"]}, {"t": 15, "type": "key", "name": "Enter"},
    {"t": 15.5, "type": "type", "text": account["password"]}, {"t": 20, "type": "key", "name": "Enter"},
    tap(25, "charts-play-lead"),
] + json.loads(sys.argv[2])
json.dump({"events": events}, open(sys.argv[1], "w"))
PY
w() { cygpath -w "$1"; }
size=(--size "${SIZE:-1280x820}")
[ -n "${SCALE:-}" ] && size+=(--scale "$SCALE")
APPDATA=$(w "$out/appdata") LOCALAPPDATA=$(w "$out/local") RUNE_DIRS_ROOT=$(w "$out/dirs") \
  timeout 180 "$here/target/debug/musify.exe" --realtime --script "$(w "$out/script.json")" \
  --snap "$(w "$out/$name.png")" --tree "$(w "$out/$name.json")" --at "$at" "${size[@]}" \
  > "$out/run.log" 2>&1 || echo "musify exited with $? (see $out/run.log)"
grep -v 'spectrum\|^rune:\|ICU4X' "$out/run.log" | tail -8
