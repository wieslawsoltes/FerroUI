#!/usr/bin/env bash
set -euo pipefail

# Hermetic Linux x64/ARM64 builder for Google VROOOM software Vulkan 1.4.369 ICD
# (FerroUI 0.7.0 #2482). Stages deterministic release and hardened+perfetto
# shared libraries strictly outside Cargo.toml over the Vulkan Loader ICD v7 ABI.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
PIN_FILE="$SCRIPT_DIR/vrooom-linux.version.json"

usage() {
  cat <<'EOF'
Usage: scripts/ci/build-vrooom-linux.sh [options]

Options:
  --rid <linux-x64|linux-arm64>   Target Linux RID (default: auto-detect host)
  --variant <release|hardened|all> Variant(s) to build (default: all)
  --out-dir <path>                Artifact root (default: <repo>/artifacts/vrooom-linux)
  --source-dir <path>             Optional pre-cloned google/vrooom checkout
  --target-dir <path>             Optional Cargo target directory cache
  --verify                        Verify staged SHA256SUMS and manifests without rebuilding
  --print-env <profile>           Print export lines for ci-fast|ci-hardened|desktop-fallback|android-sphal
  --print-cache-key               Print deterministic CI cache key for pinned commit + RID + rustc
  -h, --help                      Show this help
EOF
}

detect_rid() {
  local arch
  arch="$(uname -m)"
  case "$arch" in
    x86_64|amd64) echo "linux-x64" ;;
    aarch64|arm64) echo "linux-arm64" ;;
    *) echo "error: unsupported 64-bit Linux architecture '$arch' (VROOOM requires 64-bit Linux)" >&2; exit 2 ;;
  esac
}

rid_to_triple() {
  case "$1" in
    linux-x64) echo "x86_64-unknown-linux-gnu" ;;
    linux-arm64) echo "aarch64-unknown-linux-gnu" ;;
    *) echo "error: unsupported RID '$1' (expected linux-x64 or linux-arm64)" >&2; exit 2 ;;
  esac
}

json_query() {
  python3 - "$PIN_FILE" "$@" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
cmd = sys.argv[2]
if cmd == "field":
    print(data[sys.argv[3]])
elif cmd == "profile-variant":
    prof = sys.argv[3]
    if prof not in data["profiles"]:
        sys.exit(f"unknown profile: {prof}")
    print(data["profiles"][prof]["variant"])
elif cmd == "profile-env":
    prof = sys.argv[3]
    if prof not in data["profiles"]:
        sys.exit(f"unknown profile: {prof}")
    for k, v in data["profiles"][prof]["env"].items():
        print(f"export {k}={v}")
else:
    sys.exit(f"unknown command: {cmd}")
PY
}

RID=""
VARIANT="all"
OUT_DIR="$REPO_ROOT/artifacts/vrooom-linux"
SOURCE_DIR="${VROOOM_SOURCE:-}"
TARGET_DIR="${VROOOM_TARGET_DIR:-}"
VERIFY_ONLY=0
PRINT_ENV=""
PRINT_CACHE_KEY=0

require_arg() {
  if [[ $# -lt 2 || -z "$2" ]]; then
    echo "error: option '$1' requires a value" >&2
    usage >&2
    exit 2
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --rid) require_arg "$@"; RID="$2"; shift 2 ;;
    --variant) require_arg "$@"; VARIANT="$2"; shift 2 ;;
    --out-dir) require_arg "$@"; OUT_DIR="$2"; shift 2 ;;
    --source-dir) require_arg "$@"; SOURCE_DIR="$2"; shift 2 ;;
    --target-dir) require_arg "$@"; TARGET_DIR="$2"; shift 2 ;;
    --verify) VERIFY_ONLY=1; shift ;;
    --print-env) require_arg "$@"; PRINT_ENV="$2"; shift 2 ;;
    --print-cache-key) PRINT_CACHE_KEY=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown option '$1'" >&2; usage >&2; exit 2 ;;
  esac
done

[[ -n "$RID" ]] || RID="$(detect_rid)"
TARGET_TRIPLE="$(rid_to_triple "$RID")"
VROOOM_REPO="$(json_query field repository)"
VROOOM_COMMIT="$(json_query field commit)"
VROOOM_API_VERSION="$(json_query field vulkanApiVersion)"
ICD_FORMAT_VERSION="$(json_query field icdFileFormatVersion)"

if [[ ! "$VROOOM_COMMIT" =~ ^[0-9a-f]{40}$ ]]; then
  echo "error: pinned VROOOM commit '$VROOOM_COMMIT' must be a full 40-character lowercase SHA-1" >&2
  exit 2
fi

if [[ "$PRINT_CACHE_KEY" -eq 1 ]]; then
  RUSTC_VER="$(rustc --version 2>/dev/null | awk '{print $2}' || echo unknown)"
  echo "ferroui-vrooom-${RID}-${VROOOM_COMMIT:0:12}-rustc-${RUSTC_VER}"
  exit 0
fi

if [[ -n "$PRINT_ENV" ]]; then
  PROF_VARIANT="$(json_query profile-variant "$PRINT_ENV")"
  ICD_PATH="$OUT_DIR/$RID/$PROF_VARIANT/vrooom_icd.json"
  echo "export VK_DRIVER_FILES=\"$ICD_PATH\""
  json_query profile-env "$PRINT_ENV"
  exit 0
fi

verify_artifacts() {
  local stage_root="$OUT_DIR/$RID"
  local variants_to_check=()
  case "$VARIANT" in
    all) variants_to_check=(release hardened) ;;
    release|hardened) variants_to_check=("$VARIANT") ;;
    *) echo "error: invalid variant '$VARIANT'" >&2; exit 2 ;;
  esac

  if [[ ! -f "$stage_root/SHA256SUMS" ]]; then
    echo "error: missing $stage_root/SHA256SUMS" >&2
    exit 1
  fi
  (cd "$stage_root" && sha256sum -c SHA256SUMS)
  for v in "${variants_to_check[@]}"; do
    local vdir="$stage_root/$v"
    for f in libvulkan_vrooom.so vrooom_icd.json BUILD-MANIFEST.txt LICENSE; do
      [[ -f "$vdir/$f" ]] || { echo "error: missing $vdir/$f" >&2; exit 1; }
    done
    grep -q "\"api_version\": \"$VROOOM_API_VERSION\"" "$vdir/vrooom_icd.json" || {
      echo "error: unexpected api_version in $vdir/vrooom_icd.json" >&2
      exit 1
    }
    grep -q "commit=$VROOOM_COMMIT" "$vdir/BUILD-MANIFEST.txt" || {
      echo "error: commit mismatch in $vdir/BUILD-MANIFEST.txt" >&2
      exit 1
    }
  done
  echo "Verified VROOOM Linux artifacts in $stage_root ($VARIANT)."
}

if [[ "$VERIFY_ONLY" -eq 1 ]]; then
  verify_artifacts
  exit 0
fi

for cmd in cargo rustc git sha256sum python3; do
  command -v "$cmd" >/dev/null 2>&1 || { echo "error: required tool '$cmd' not found in PATH" >&2; exit 1; }
done

WORK_TMP=""
cleanup() {
  [[ -n "$WORK_TMP" && -d "$WORK_TMP" ]] && rm -rf "$WORK_TMP"
}
trap cleanup EXIT

if [[ -z "$SOURCE_DIR" ]]; then
  WORK_TMP="$(mktemp -d)"
  SOURCE_DIR="$WORK_TMP/vrooom"
  git init -q "$SOURCE_DIR"
  git -C "$SOURCE_DIR" remote add origin "$VROOOM_REPO"
  git -C "$SOURCE_DIR" fetch --depth 1 origin "$VROOOM_COMMIT"
  git -C "$SOURCE_DIR" checkout -q --detach FETCH_HEAD
fi

ACTUAL_COMMIT="$(git -C "$SOURCE_DIR" rev-parse HEAD)"
if [[ "$ACTUAL_COMMIT" != "$VROOOM_COMMIT" ]]; then
  echo "error: source checkout HEAD ($ACTUAL_COMMIT) != pinned commit ($VROOOM_COMMIT)" >&2
  exit 1
fi

HOST_RID="$(detect_rid)"
STAGE_ROOT="$OUT_DIR/$RID"
mkdir -p "$STAGE_ROOT"

if [[ -z "$TARGET_DIR" ]]; then
  TARGET_DIR="$SOURCE_DIR/target"
fi

RUSTC_VER="$(rustc --version)"
CLANG_VER="$(clang --version 2>/dev/null | head -n 1 || echo unavailable)"

build_variant() {
  local v="$1"
  local vdir="$STAGE_ROOT/$v"
  mkdir -p "$vdir"

  local cargo_cmd=(cargo build --locked --manifest-path "$SOURCE_DIR/Cargo.toml" --workspace --release)
  local features="default"
  local lib_path=""
  if [[ "$v" == "hardened" ]]; then
    cargo_cmd+=(--features "hardened,perfetto,workload-hist")
    features="hardened,perfetto,workload-hist"
  fi

  local sub_target="$TARGET_DIR/$v"
  if [[ "$RID" != "$HOST_RID" ]]; then
    cargo_cmd+=(--target "$TARGET_TRIPLE")
    lib_path="$sub_target/$TARGET_TRIPLE/release/libvulkan_vrooom.so"
  else
    # Reuse cached release artifact if present in shared target dir for the release variant
    if [[ "$v" == "release" && -f "$TARGET_DIR/release/libvulkan_vrooom.so" && ! -d "$sub_target" ]]; then
      sub_target="$TARGET_DIR"
    fi
    lib_path="$sub_target/release/libvulkan_vrooom.so"
  fi

  echo "[vrooom] Building $v ($RID / $TARGET_TRIPLE) features=$features ..."
  CARGO_TARGET_DIR="$sub_target" "${cargo_cmd[@]}"

  [[ -f "$lib_path" ]] || { echo "error: expected built ICD at $lib_path" >&2; exit 1; }
  cp -f "$lib_path" "$vdir/libvulkan_vrooom.so"
  chmod 0755 "$vdir/libvulkan_vrooom.so"

  if [[ -f "$SOURCE_DIR/LICENSE" ]]; then
    cp -f "$SOURCE_DIR/LICENSE" "$vdir/LICENSE"
  else
    cat >"$vdir/LICENSE" <<'LIC'
Google VROOOM is licensed under the Apache License, Version 2.0 (Copyright Google LLC).
LIC
  fi

  cat >"$vdir/vrooom_icd.json" <<EOF
{
  "file_format_version": "$ICD_FORMAT_VERSION",
  "ICD": {
    "library_path": "./libvulkan_vrooom.so",
    "api_version": "$VROOOM_API_VERSION"
  }
}
EOF

  cat >"$vdir/BUILD-MANIFEST.txt" <<EOF
project=google/vrooom
repository=$VROOOM_REPO
commit=$VROOOM_COMMIT
license=Apache-2.0
rid=$RID
target_triple=$TARGET_TRIPLE
variant=$v
features=$features
vulkan_api_version=$VROOOM_API_VERSION
conformance_version=0.0.0.0
rustc=$RUSTC_VER
clang=$CLANG_VER
EOF
}

case "$VARIANT" in
  all)
    build_variant release
    build_variant hardened
    ;;
  release|hardened)
    build_variant "$VARIANT"
    ;;
  *)
    echo "error: invalid variant '$VARIANT' (expected release, hardened, or all)" >&2
    exit 2
    ;;
esac

# Emit deterministic SHA256SUMS across all staged files for this RID
(
  cd "$STAGE_ROOT"
  rm -f SHA256SUMS
  find . -maxdepth 2 -type f ! -name SHA256SUMS | LC_ALL=C sort | sed 's|^\./||' | xargs sha256sum > SHA256SUMS
)

# Maintain top-level release/hardened symlinks pointing to the built host RID for convenience
for v in release hardened; do
  if [[ -d "$STAGE_ROOT/$v" ]]; then
    ln -sfn "$RID/$v" "$OUT_DIR/$v"
  fi
done

verify_artifacts
