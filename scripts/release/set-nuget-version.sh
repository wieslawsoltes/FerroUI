#!/bin/sh
# set-nuget-version.sh [--avalonia VER] [--skia VER] [--skia-v4 VER] [--suffix ferroui.N]
# Atomically updates bindings/native-platforms.json, bindings/avalonia/Directory.Build.props,
# and bindings/skia/Directory.Build.props, then verifies consistency. See docs/release.md.
set -eu
if [ "$#" -lt 1 ]; then
  echo "usage: scripts/release/set-nuget-version.sh [--avalonia VER] [--skia VER] [--skia-v4 VER] [--suffix ferroui.N]" >&2
  exit 2
fi
exec python3 "$(dirname "$0")/nuget_packages.py" set-version "$@"
