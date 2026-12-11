#!/usr/bin/env bash
# Runs the Cranpose UI benchmark (gauntlet, wall, patchwork) on an iOS Simulator for Skia, ProGPU,
# ProGPU.Rust, or Quartz Metal, collecting `PERF_RESULT` JSON and simulator screenshots.
#
#   scripts/ios/sim-gauntlet.sh <device name or udid> [options]
#
#   --backend <name>      skia (default), progpu, progpu-rust, quartz-metal
#   --scenarios <list>    comma-separated scenarios (default: gauntlet,wall,patchwork)
#   --tier <n>            load tier (default: 5)
#   --frames <n>          measured frames (default: 60)
#   --warmup <n>          warmup frames (default: 15)
#   --profile <name>      cargo profile: release (default) or dev
#   --keep                leave the simulator booted and the app installed
#   --no-build            reuse already built binary
#   --out <dir>           output directory for logs/results/screenshots
set -euo pipefail

device=""
backend="skia"
scenarios="gauntlet,wall,patchwork"
tier=5
frames=60
warmup=15
profile="release"
keep=0
no_build=0
out=""
timeout=180

while [ $# -gt 0 ]; do
  case "$1" in
    --backend) backend="$2"; shift 2 ;;
    --scenarios) scenarios="$2"; shift 2 ;;
    --tier) tier="$2"; shift 2 ;;
    --frames) frames="$2"; shift 2 ;;
    --warmup) warmup="$2"; shift 2 ;;
    --profile) profile="$2"; shift 2 ;;
    --keep) keep=1; shift ;;
    --no-build) no_build=1; shift ;;
    --out) out="$2"; shift 2 ;;
    --timeout) timeout="$2"; shift 2 ;;
    -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "sim-gauntlet.sh: unknown option: $1" >&2; exit 2 ;;
    *) device="$1"; shift ;;
  esac
done

case "$backend" in
  skia|progpu|progpu-rust|quartz-metal) ;;
  *) echo "Unknown backend: $backend (skia, progpu, progpu-rust, quartz-metal)" >&2; exit 2 ;;
esac
[ -n "$device" ] || { echo "usage: scripts/ios/sim-gauntlet.sh <device name or udid> [options]" >&2; exit 2; }

root="$(cd "$(dirname "$0")/../.." && pwd)"
target_dir="${CARGO_TARGET_DIR:-$root/target}"
out="${out:-$target_dir/ios-gauntlet/$backend}"
shots="$HOME/Library/Caches/ferroui-ios-gauntlet/$backend"
mkdir -p "$out" "$shots"

udid_pattern='[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}'
if printf '%s' "$device" | grep -Eq "^$udid_pattern\$"; then
  udid="$device"
else
  udid="$(xcrun simctl list devices available | grep -F "    $device (" | head -n 1 | grep -Eo "$udid_pattern" | head -n 1)"
fi
[ -n "${udid:-}" ] || { echo "sim-gauntlet.sh: device not found: $device" >&2; exit 2; }

bundle_id="org.ferroui.gauntlet-benchmark-$backend"
cargo_bin="${FERROUI_CARGO:-cargo}"
if [ "$no_build" = 0 ]; then
  cargo_args=(build -p gauntlet-benchmark-ios --bin gauntlet-benchmark-ios --target aarch64-apple-ios-sim)
  [ "$profile" != "dev" ] && cargo_args+=(--profile "$profile")
  if [ "$backend" != "skia" ]; then
    cargo_args+=(--no-default-features --features "$backend")
  fi
  CARGO_TARGET_DIR="$target_dir" "$cargo_bin" "${cargo_args[@]}"
fi

bundle_args=(--package gauntlet-benchmark-ios --bin gauntlet-benchmark-ios --profile "$profile" \
  --name "Gauntlet-$backend" --bundle-id "$bundle_id" --no-build --high-refresh-rate)
app="$(CARGO_TARGET_DIR="$target_dir" "$root/scripts/ios/bundle.sh" "${bundle_args[@]}" | tail -n 1)"
[ -d "$app" ] || { echo "sim-gauntlet.sh: bundle missing at $app" >&2; exit 2; }

line="$(xcrun simctl list devices | grep -F "$udid" | head -n 1)"
if ! printf '%s' "$line" | grep -q '(Booted)'; then
  xcrun simctl boot "$udid"
fi
xcrun simctl bootstatus "$udid" -b >/dev/null
xcrun simctl install "$udid" "$app"

cleanup() {
  if [ "$keep" = 0 ]; then
    xcrun simctl uninstall "$udid" "$bundle_id" >/dev/null 2>&1 || true
    xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

failed=0
IFS=',' read -r -a scenario_list <<< "$scenarios"
for scenario in "${scenario_list[@]}"; do
  log="$out/$scenario-tier$tier.log"
  shot="$shots/$scenario-tier$tier.png"
  rm -f "$log" "$shot"
  echo "== iOS Simulator Cranpose: backend=$backend scenario=$scenario tier=$tier frames=$frames warmup=$warmup"
  SIMCTL_CHILD_PERF_SCENARIO="$scenario" \
  SIMCTL_CHILD_PERF_TIER="$tier" \
  SIMCTL_CHILD_PERF_MEASURE_FRAMES="$frames" \
  SIMCTL_CHILD_PERF_WARMUP_FRAMES="$warmup" \
  SIMCTL_CHILD_PERF_REPORT=1 \
  SIMCTL_CHILD_FERROUI_RENDERER="$backend" \
    xcrun simctl launch --console-pty --terminate-running-process "$udid" "$bundle_id" > "$log" 2>&1 &
  launch_pid=$!

  deadline=$(( $(date +%s) + timeout ))
  got_result=0
  took_shot=0
  while [ "$(date +%s)" -lt "$deadline" ]; do
    if [ "$took_shot" = 0 ] && grep -q 'PERF first_frame' "$log" 2>/dev/null; then
      sleep 1
      xcrun simctl io "$udid" screenshot "$shot" >/dev/null 2>&1 || true
      took_shot=1
    fi
    if grep -q 'PERF_RESULT ' "$log" 2>/dev/null; then
      got_result=1
      break
    fi
    if ! kill -0 "$launch_pid" 2>/dev/null; then
      break
    fi
    sleep 0.5
  done
  xcrun simctl terminate "$udid" "$bundle_id" >/dev/null 2>&1 || true
  kill "$launch_pid" >/dev/null 2>&1 || true
  wait "$launch_pid" >/dev/null 2>&1 || true

  if [ "$got_result" = 1 ]; then
    if grep -q 'no WebGPU device, nothing is drawn' "$log" 2>/dev/null; then
      echo "FAIL: iOS $backend $scenario fell back to no WebGPU device (see $log)" >&2
      tail -n 30 "$log" >&2 || true
      failed=1
    else
      grep 'PERF_RESULT ' "$log" | tail -n 1 | tee "$out/$scenario-tier$tier.result.txt"
      cp "$shot" "$out/$scenario-tier$tier.png" 2>/dev/null || true
    fi
  else
    echo "FAIL: iOS $backend $scenario did not emit PERF_RESULT (see $log)" >&2
    tail -n 30 "$log" >&2 || true
    failed=1
  fi
done
exit "$failed"
