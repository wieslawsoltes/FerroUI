#!/usr/bin/env bash
set -euo pipefail

# Backwards-compatible entry point for building & packing the FerroUI.Avalonia.* + FerroUI.SkiaSharp.*
# NuGet suite. Delegates to the cross-platform Python build & packing engine (`scripts/native_build.py`
# and `scripts/pack_nuget_suite.py`) using `bindings/native-platforms.json`.
#
# Environment variables:
#   FERRO_CONFIG               Managed build configuration (default: Release)
#   FERRO_PACKAGE_VERSION      Avalonia package version (default: 12.2.1-ferroui.1)
#   FERRO_SKIA_PACKAGE_VERSION SkiaSharp package version (default: 3.119.4-ferroui.1)
#   FERRO_NATIVE_PROFILE       Cargo profile ('auto': the one the packages ship, bindings/native-platforms.json)
#   FERRO_NATIVE_RIDS          Comma-separated RIDs to build locally (default: host)
#   FERRO_NATIVE_FLAVORS       Comma-separated Avalonia flavors to build (default: full; e.g. full,vello,headless)
#   FERRO_NATIVE_STAGE         Existing pre-staged multi-platform native directory (skips local Rust build if set)
#   FERRO_REQUIRE_RIDS         Optional required RIDs enforcement ('desktop', 'all', or csv)
#   FERRO_INCLUDE_STATIC_LIB   Set to 1 to also stage .a/.lib archives for NativeAOT
#   DOTNET_BIN                 dotnet executable (default: dotnet)

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AVALONIA_ROOT="$REPO_ROOT/bindings/avalonia"
CONFIG="${FERRO_CONFIG:-Release}"
VERSION="${FERRO_PACKAGE_VERSION:-12.2.1-ferroui.1}"
SKIA_VERSION="${FERRO_SKIA_PACKAGE_VERSION:-3.119.4-ferroui.1}"
OUT_DIR="${1:-$AVALONIA_ROOT/artifacts/nuget}"
NATIVE_PROFILE="${FERRO_NATIVE_PROFILE:-auto}"
NATIVE_RIDS="${FERRO_NATIVE_RIDS:-host}"
NATIVE_FLAVORS="${FERRO_NATIVE_FLAVORS:-full}"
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
  IFS=',' read -ra FLAVORS <<< "$NATIVE_FLAVORS"
  for rid in "${RIDS[@]}"; do
    rid="${rid// /}"
    [[ -z "$rid" ]] && continue
    STATIC_ARGS=()
    if [[ "${FERRO_INCLUDE_STATIC_LIB:-0}" == "1" ]]; then
      STATIC_ARGS+=(--include-static)
    fi
    # Build Skia C ABI once per RID
    "$PYTHON_BIN" "$REPO_ROOT/scripts/native_build.py" build \
      --rid "$rid" --crate skia --profile "$NATIVE_PROFILE" --out "$STAGE_DIR" "${STATIC_ARGS[@]}"
    # Build every requested Avalonia flavor for this RID
    for flv in "${FLAVORS[@]}"; do
      flv="${flv// /}"
      [[ -z "$flv" ]] && continue
      "$PYTHON_BIN" "$REPO_ROOT/scripts/native_build.py" build \
        --rid "$rid" --crate avalonia --flavor "$flv" --profile "$NATIVE_PROFILE" --out "$STAGE_DIR" "${STATIC_ARGS[@]}"
    done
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
  --avalonia-version "$VERSION" \
  --skia-version "$SKIA_VERSION" \
  --dotnet "$DOTNET_BIN" \
  "${REQ_ARGS[@]}"
