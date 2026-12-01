#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo 'Pass the Linux VSIX to test.' >&2
  exit 2
fi

session=$(mktemp -d "${TMPDIR:-/tmp}/ferroui-orca-session.XXXXXX")
cleanup() {
  # The private D-Bus portal mounts can take a moment to disconnect.
  local attempt
  for ((attempt = 0; attempt < 10; attempt++)); do
    if rm -rf --one-file-system -- "$session" 2>/dev/null; then return; fi
    sleep .2
  done
  rm -rf --one-file-system -- "$session"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$session"
export XDG_SESSION_TYPE=x11 GDK_BACKEND=x11
export GSETTINGS_BACKEND=memory LC_ALL=C.UTF-8
export FERROUI_TEST_INSTALLED_ORCA=1 FERROUI_TEST_INSTALLED_GESTURES=1
unset NO_AT_BRIDGE AT_SPI_BUS_ADDRESS WAYLAND_DISPLAY WAYLAND_SOCKET

dbus-run-session -- xvfb-run -a -s '-screen 0 1280x900x24' bash -s -- "$1" <<'WORKBENCH'
set -euo pipefail
openbox --sm-disable </dev/null &
window_manager=$!
stop_window_manager() {
  kill "$window_manager" 2>/dev/null || true
  wait "$window_manager" 2>/dev/null || true
}
trap stop_window_manager EXIT
npm run test:vsix -- "$1"
WORKBENCH
