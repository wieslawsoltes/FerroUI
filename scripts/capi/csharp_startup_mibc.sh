#!/usr/bin/env bash
# Capture a .NET startup .mibc profile for CoreCLR Trimmed/Partial Composite ReadyToRun
# (docs/c-abi-languages.md, section 10).
#
# Workflow:
#   1. Publish the application as self-contained trimmed CoreCLR without R2R so every startup
#      method is JIT-compiled and recorded in the EventPipe trace.
#   2. Launch the executable under `dotnet-trace collect` with `FERROUI_SMOKE_EXIT_MS` (or a
#      custom workload) to record startup method compilation/execution events into a `.nettrace`.
#   3. Convert the `.nettrace` into a `.mibc` profile with `dotnet-pgo create-mibc`.
#   4. Re-publish with `-p:FerroDeployMode=CoreClrCompositeR2R -p:FerroStartupMibc=<out.mibc>`
#      (and `-p:FerroPartialReadyToRun=true` on .NET 11+ to leave cold methods as compact IL).
#
# Usage:
#   scripts/capi/csharp_startup_mibc.sh --app <published_exe> --ref-dir <publish_dir> \
#       --out <startup.mibc> [--smoke-exit-ms 3000] [--library /path/to/libferroui_capi.dylib]
#   scripts/capi/csharp_startup_mibc.sh --check-tools

set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  csharp_startup_mibc.sh --app <exe> --ref-dir <dir> --out <file.mibc> [options]
  csharp_startup_mibc.sh --check-tools

Options:
  --app <path>            Published executable to profile
  --ref-dir <dir>         Directory containing the app & runtime assemblies (usually publish dir)
  --out <path>            Output .mibc file path
  --library <path>        Optional FERROUI_LIBRARY path exported while profiling
  --smoke-exit-ms <ms>    FERROUI_SMOKE_EXIT_MS value (default: 3000; 0 to disable)
  --keep-trace <path>     Keep the intermediate .nettrace at this path
  --check-tools           Check availability of dotnet-trace and dotnet-pgo and exit
  -h, --help              Show this help
EOF
}

APP=""
REF_DIR=""
OUT=""
LIBRARY=""
SMOKE_MS="3000"
KEEP_TRACE=""
CHECK_ONLY="0"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app) APP="$2"; shift 2 ;;
    --ref-dir) REF_DIR="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    --library) LIBRARY="$2"; shift 2 ;;
    --smoke-exit-ms) SMOKE_MS="$2"; shift 2 ;;
    --keep-trace) KEEP_TRACE="$2"; shift 2 ;;
    --check-tools) CHECK_ONLY="1"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown option '$1'" >&2; usage >&2; exit 2 ;;
  esac
done

check_tools() {
  local missing=0
  if ! command -v dotnet-trace >/dev/null 2>&1; then
    echo "missing: dotnet-trace (install with: dotnet tool install -g dotnet-trace)" >&2
    missing=1
  fi
  if ! command -v dotnet-pgo >/dev/null 2>&1; then
    echo "missing: dotnet-pgo (install with: dotnet tool install -g dotnet-pgo)" >&2
    missing=1
  fi
  return "$missing"
}

if [[ "$CHECK_ONLY" == "1" ]]; then
  check_tools
  echo "ok: dotnet-trace and dotnet-pgo are available"
  exit 0
fi

if [[ -z "$APP" || -z "$REF_DIR" || -z "$OUT" ]]; then
  echo "error: --app, --ref-dir, and --out are required" >&2
  usage >&2
  exit 2
fi

if [[ ! -x "$APP" ]]; then
  echo "error: executable not found or not executable: $APP" >&2
  exit 1
fi

check_tools

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/ferroui-mibc.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

TRACE_FILE="${KEEP_TRACE:-$TMP_DIR/startup.nettrace}"
mkdir -p "$(dirname "$OUT")" "$(dirname "$TRACE_FILE")"

# Collect JIT + method + loader events required by dotnet-pgo create-mibc.
PROVIDERS="Microsoft-Windows-DotNETRuntime:0x14C14FCCBD:5"

echo "Tracing startup of $APP -> $TRACE_FILE"
(
  if [[ -n "$LIBRARY" ]]; then
    export FERROUI_LIBRARY="$LIBRARY"
  fi
  if [[ "$SMOKE_MS" != "0" ]]; then
    export FERROUI_SMOKE_EXIT_MS="$SMOKE_MS"
  fi
  dotnet-trace collect \
    --output "$TRACE_FILE" \
    --providers "$PROVIDERS" \
    -- "$APP"
)

echo "Converting trace to MIBC -> $OUT"
dotnet-pgo create-mibc \
  --trace "$TRACE_FILE" \
  --output "$OUT" \
  --reference "$REF_DIR"

ls -lh "$OUT"
echo "Done. Publish with:"
echo "  dotnet publish -c Release -p:FerroDeployMode=CoreClrCompositeR2R -p:FerroStartupMibc=$OUT"
