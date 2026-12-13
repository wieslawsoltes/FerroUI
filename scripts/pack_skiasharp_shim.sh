#!/usr/bin/env bash
set -euo pipefail

# Backwards-compatible entry point for building & packing standalone FerroUI.SkiaSharp.* NuGets.
# Delegates to `scripts/native_build.py` and `scripts/pack_nuget_suite.py --skia-only`.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SKIA_ROOT="$REPO_ROOT/bindings/skia"
CONFIG="${FERRO_CONFIG:-Release}"
SKIA_VERSION="${FERRO_SKIA_PACKAGE_VERSION:-3.119.4-ferroui.1}"
OUT_DIR="${1:-$SKIA_ROOT/artifacts/nuget}"
NATIVE_PROFILE="${FERRO_NATIVE_PROFILE:-release-unwind}"
NATIVE_RIDS="${FERRO_NATIVE_RIDS:-host}"
DOTNET_BIN="${DOTNET_BIN:-dotnet}"

PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN="python"

TEMP_STAGE=""
if [[ -n "${FERRO_NATIVE_STAGE:-}" ]]; then
  STAGE_DIR="$FERRO_NATIVE_STAGE"
else
  TEMP_STAGE="$(mktemp -d)"
  trap 'rm -rf "$TEMP_STAGE"' EXIT
  STAGE_DIR="$TEMP_STAGE"

  IFS=',' read -ra RIDS <<< "$NATIVE_RIDS"
  for rid in "${RIDS[@]}"; do
    rid="${rid// /}"
    [[ -z "$rid" ]] && continue
    STATIC_ARGS=()
    if [[ "${FERRO_INCLUDE_STATIC_LIB:-0}" == "1" ]]; then
      STATIC_ARGS+=(--include-static)
    fi
    "$PYTHON_BIN" "$REPO_ROOT/scripts/native_build.py" build \
      --rid "$rid" --crate skia --profile "$NATIVE_PROFILE" --out "$STAGE_DIR" "${STATIC_ARGS[@]}"
  done
fi

REQ_ARGS=()
if [[ -n "${FERRO_REQUIRE_RIDS:-}" ]]; then
  REQ_ARGS+=(--require-rids "$FERRO_REQUIRE_RIDS")
fi

"$PYTHON_BIN" "$REPO_ROOT/scripts/pack_nuget_suite.py" \
  --native-stage "$STAGE_DIR" \
  --out "$OUT_DIR" \
  --config "$CONFIG" \
  --skia-version "$SKIA_VERSION" \
  --dotnet "$DOTNET_BIN" \
  --skia-only \
  "${REQ_ARGS[@]}"
