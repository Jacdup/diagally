#!/usr/bin/env bash
# Run on a private virtual display. A visible window alone can hide a failed WebView.
set -euo pipefail
export LANG=C.UTF-8 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1
export WEBKIT_DISABLE_DMABUF_RENDERER=1
work=$(mktemp -d)
export XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache"

/usr/bin/diagally &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..20}; do
  sleep 1
  kill -0 "$pid"
  import -window root "$work/display.png"
  tesseract "$work/display.png" "$work/screen" --psm 11 2>/dev/null
  if grep -qi 'Connect your adapter' "$work/screen.txt"; then
    echo "The installed app rendered the connection screen."
    exit 0
  fi
done
cat "$work/screen.txt"
echo "The connection screen did not appear." >&2
exit 1
