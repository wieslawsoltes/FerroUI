#!/usr/bin/env bash
# Saves what is on the screen of the Xbox right now, through Device Portal (docs/porting/uwp-xbox.md,
# section 5). Adapted from the script of the same name of a sister project.
#
#   XBOX_HOST=<console address> scripts/uwp/console/xbox-screenshot.sh [out.png]
#
# Set XBOX_USER and XBOX_PASS too if Device Portal authentication is turned on in Dev Home.
set -euo pipefail
# On a machine that shares one console between projects, take the console lock first
# (`xbox-lock claim FerroUI "<what>" <minutes>`); this refuses to run while someone else holds it.
if command -v xbox-lock >/dev/null 2>&1; then
  xbox-lock check FerroUI || exit 3
fi
HOST="${XBOX_HOST:?Set XBOX_HOST to the address of the Xbox (shown in Dev Home)}"
OUT="${1:-xbox-$(date +%Y%m%d-%H%M%S).png}"
AUTH=()
[[ -n "${XBOX_USER:-}" ]] && AUTH=(--user "$XBOX_USER:${XBOX_PASS:-}")
curl -fsSk "${AUTH[@]}" -o "$OUT" "https://$HOST:11443/ext/screenshot?download=true"
echo "$OUT"
