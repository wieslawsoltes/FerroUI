#!/usr/bin/env bash
# Runs the Cranpose UI benchmark (gauntlet, wall, patchwork) on an Android Emulator for Skia
# (EGL / Vulkan / Software), ProGPU, or ProGPU.Rust, collecting `PERF_RESULT` JSON and screenshots.
#
#   scripts/android/emu-gauntlet.sh [options]
#
#   --backend <name>      skia (default, EGL), skia-vulkan, skia-software, progpu, progpu-rust
#   --scenarios <list>    comma-separated scenarios (default: gauntlet,wall,patchwork)
#   --tier <n>            load tier (default: 5)
#   --frames <n>          measured frames (default: 60)
#   --warmup <n>          warmup frames (default: 15)
#   --profile <name>      release (default) or debug
#   --gpu <mode>          host (default for GPU backends) or swiftshader_indirect
#   --keep                leave emulator running
#   --no-build            reuse already built APK
#   --out <dir>           output directory
set -euo pipefail

backend="skia"
scenarios="gauntlet,wall,patchwork"
tier=5
frames=60
warmup=15
profile="release"
gpu=""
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
    --gpu) gpu="$2"; shift 2 ;;
    --keep) keep=1; shift ;;
    --no-build) no_build=1; shift ;;
    --out) out="$2"; shift 2 ;;
    --timeout) timeout="$2"; shift 2 ;;
    -h|--help) sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "emu-gauntlet.sh: unknown option: $1" >&2; exit 2 ;;
  esac
done

case "$backend" in
  skia|skia-vulkan|skia-software|progpu|progpu-rust) ;;
  *) echo "Unknown backend: $backend (skia, skia-vulkan, skia-software, progpu, progpu-rust)" >&2; exit 2 ;;
esac

repo="$(cd "$(dirname "$0")/../.." && pwd)"
. "$repo/scripts/android/env.sh"
. "$repo/scripts/android/emu-common.sh"

build_dir="${FERROUI_ANDROID_BUILD_DIR:-${CARGO_TARGET_DIR:-$repo/target}/android}"
out="${out:-$build_dir/emu-gauntlet/$backend}"
mkdir -p "$out"
[ -n "$gpu" ] || gpu="host"

apk_args=(package --package gauntlet-benchmark-android)
[ "$profile" = "release" ] && apk_args+=(--release)
rendering_prop="egl"
renderer_prop="skia"
case "$backend" in
  skia) rendering_prop="egl"; renderer_prop="skia" ;;
  skia-vulkan) apk_args+=(--features vulkan); rendering_prop="vulkan"; renderer_prop="skia" ;;
  skia-software) rendering_prop="software"; renderer_prop="skia" ;;
  progpu) apk_args+=(--no-default-features --features progpu); rendering_prop="vulkan"; renderer_prop="progpu" ;;
  progpu-rust) apk_args+=(--no-default-features --features progpu-rust); rendering_prop="vulkan"; renderer_prop="progpu-rust" ;;
esac

apk="$build_dir/gauntlet-benchmark-android-arm64-v8a-$profile.apk"
if [ "$no_build" = 0 ]; then
  "$repo/scripts/android/apk.sh" "${apk_args[@]}" | tee "$out/apk.log"
  built_apk="$(sed -n 's/^APK: //p' "$out/apk.log" | tail -n 1)"
  [ -n "$built_apk" ] && apk="$built_apk"
fi
[ -f "$apk" ] || { echo "APK not found: $apk" >&2; exit 2; }

application_id="org.ferroui.gauntlet.benchmark.android"
activity="$application_id/org.ferroui.android.FerroMainActivity"

cleanup() {
  if [ "$keep" = 0 ]; then
    if [ "${emulator_started:-0}" = 1 ]; then
      ADB_TIMEOUT=60 adb_do uninstall "$application_id" >/dev/null 2>&1 || true
    fi
    emu_stop
  fi
}
trap cleanup EXIT

emu_start "$gpu" "$out/emulator.log"
adb_shell settings put secure immersive_mode_confirmations confirmed >/dev/null 2>&1 || true
emu_install "$apk" "$application_id"

failed=0
IFS=',' read -r -a scenario_list <<< "$scenarios"
for scenario in "${scenario_list[@]}"; do
  log="$out/$scenario-tier$tier.log"
  shot="$out/$scenario-tier$tier.png"
  rm -f "$log" "$shot"
  echo "== Android Emulator Cranpose: backend=$backend scenario=$scenario tier=$tier frames=$frames warmup=$warmup"

  adb_shell am force-stop "$application_id" >/dev/null 2>&1 || true
  adb_shell setprop debug.ferroui.renderer "$renderer_prop" >/dev/null 2>&1 || true
  adb_shell setprop debug.ferroui.rendering "$rendering_prop" >/dev/null 2>&1 || true
  adb_shell "run-as $application_id sh -c 'mkdir -p files && printf \"renderer=$renderer_prop\\nrendering=$rendering_prop\\nscenario=$scenario\\ntier=$tier\\nmeasure_frames=$frames\\nwarmup_frames=$warmup\\n\" > files/ferroui.properties'" >/dev/null 2>&1 || true
  adb_do logcat -c >/dev/null 2>&1 || true

  adb_shell am start -W -n "$activity" \
    --es PERF_SCENARIO "$scenario" \
    --es PERF_TIER "$tier" \
    --es PERF_MEASURE_FRAMES "$frames" \
    --es PERF_WARMUP_FRAMES "$warmup" >/dev/null

  deadline=$(( $(date +%s) + timeout ))
  got_result=0
  took_shot=0
  while [ "$(date +%s)" -lt "$deadline" ]; do
    adb_do logcat -d -v raw -s ferroui-gauntlet:I AndroidRuntime:E > "$log" 2>/dev/null || true
    if grep -q 'PERF_RESULT ' "$log" 2>/dev/null; then
      adb_do exec-out screencap -p > "$shot" 2>/dev/null || true
      took_shot=1
      got_result=1
      break
    fi
    if [ "$took_shot" = 0 ] && grep -q 'PERF first_frame' "$log" 2>/dev/null; then
      adb_do exec-out screencap -p > "$shot" 2>/dev/null || true
      took_shot=1
    fi
    if grep -q 'FATAL EXCEPTION' "$log" 2>/dev/null; then
      break
    fi
    sleep 1
  done
  adb_shell am force-stop "$application_id" >/dev/null 2>&1 || true

  if [ "$got_result" = 1 ]; then
    if adb_do logcat -d | grep -q 'no WebGPU device, nothing is drawn'; then
      echo "FAIL: Android $backend $scenario fell back to no WebGPU device (see $log)" >&2
      failed=1
    else
      grep 'PERF_RESULT ' "$log" | tail -n 1 | tee "$out/$scenario-tier$tier.result.txt"
    fi
  else
    echo "FAIL: Android $backend $scenario did not emit PERF_RESULT (see $log)" >&2
    tail -n 30 "$log" >&2 || true
    failed=1
  fi
done
exit "$failed"
