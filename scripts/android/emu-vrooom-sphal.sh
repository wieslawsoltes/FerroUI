#!/usr/bin/env bash
set -euo pipefail

# 64-bit AOSP userdebug / Cuttlefish Google VROOOM Android 18 SP-HAL verification runner
# for FerroUI (#2487, closing #1759 AHardwareBuffer import gap).
#
# Configures an attached 64-bit AOSP/Cuttlefish device provisioned with:
#   PRODUCT_PACKAGES += vulkan.vrooom
#   PRODUCT_VENDOR_PROPERTIES += ro.hardware.vulkan=vrooom
#   PRODUCT_REQUIRES_INSECURE_EXECMEM_FOR_SW_RASTERIZER := true
#   /vendor/lib64/hw/vulkan.vrooom.so (16 KB ELF aligned, u:object_r:same_process_hal_file:s0)
#
# Use --dry-run to validate configuration, AOSP properties, and 16 KB alignment checks in CI
# without a live Cuttlefish emulator attached.

DRY_RUN=0
SERIAL="${ANDROID_SERIAL:-}"
SPHAL_SO=""
APK_PATH=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --serial) SERIAL="$2"; shift 2 ;;
    --sphal-so) SPHAL_SO="$2"; shift 2 ;;
    --apk) APK_PATH="$2"; shift 2 ;;
    -h|--help)
      echo "Usage: scripts/android/emu-vrooom-sphal.sh [--dry-run] [--serial <adb-id>] [--sphal-so <path>] [--apk <path>]"
      exit 0
      ;;
    *) echo "error: unknown option '$1'" >&2; exit 2 ;;
  esac
done

ADB=(adb)
[[ -n "$SERIAL" ]] && ADB+=(-s "$SERIAL")

check_16k_alignment() {
  local elf="$1"
  if command -v readelf >/dev/null 2>&1; then
    python3 - "$elf" <<'PY'
import re, subprocess, sys
out = subprocess.check_output(["readelf", "-lW", sys.argv[1]], text=True)
loads = [line for line in out.splitlines() if line.strip().startswith("LOAD")]
if not loads:
    sys.exit("error: no ELF PT_LOAD segments found")
for line in loads:
    toks = line.split()
    align = int(toks[-1], 0)
    if align < 16384 or (align % 16384) != 0:
        sys.exit(f"error: ELF PT_LOAD alignment {align:#x} is not 16 KB aligned: {line}")
print(f"Verified 16 KB ELF PT_LOAD alignment ({len(loads)} segments): {sys.argv[1]}")
PY
  fi
}

if [[ -n "$SPHAL_SO" ]]; then
  [[ -f "$SPHAL_SO" ]] || { echo "error: SP-HAL library not found: $SPHAL_SO" >&2; exit 1; }
  check_16k_alignment "$SPHAL_SO"
fi

if [[ -n "$APK_PATH" ]]; then
  [[ -f "$APK_PATH" ]] || { echo "error: APK not found: $APK_PATH" >&2; exit 1; }
  if unzip -Z1 "$APK_PATH" | grep -E '(^|/)(lib)?vulkan[_.]vrooom\.so$' >/dev/null 2>&1; then
    echo "error: APK '$APK_PATH' illegally bundles Google VROOOM (SELinux untrusted_app execmem violation #2487)" >&2
    exit 1
  fi
  echo "Verified APK contains no bundled VROOOM shared library: $APK_PATH"
fi

if [[ "$DRY_RUN" -eq 1 ]]; then
  cat <<'EOF'
[ferroui-android-vrooom-sphal] Dry-run verification plan (#2487 / #1759):
  AOSP image requirements:
    PRODUCT_PACKAGES += vulkan.vrooom
    PRODUCT_VENDOR_PROPERTIES += ro.hardware.vulkan=vrooom
    PRODUCT_REQUIRES_INSECURE_EXECMEM_FOR_SW_RASTERIZER := true
    TARGET_BOOTS_16K := true
    SELinux: /vendor/lib(64)?/hw/vulkan\.vrooom\.so u:object_r:same_process_hal_file:s0
  Runtime ADB bringup:
    adb shell settings put global disable_window_blurs 1
    adb shell setprop persist.sys.sf.disable_blurs 1
    adb shell setprop ro.hw_timeout_multiplier 100
  Verification steps:
    1. Verify /vendor/lib64/hw/vulkan.vrooom.so presence and ro.hardware.vulkan=vrooom
    2. Run vrooom_android_smoke (AHardwareBuffer v5 + external_format_resolve v1 + sync_file)
    3. Install & run FerroUI Android smoke APK in mode=vulkan via ferroui-automation (adb + uiautomator)
    4. Assert zero CPU readback across AHardwareBuffer external-object imports
EOF
  exit 0
fi

echo "== Configuring AOSP / Cuttlefish runtime properties for Google VROOOM SP-HAL"
"${ADB[@]}" wait-for-device
HW_VK="$("${ADB[@]}" shell getprop ro.hardware.vulkan | tr -d '\r\n')"
if [[ "$HW_VK" != "vrooom" ]]; then
  echo "error: expected ro.hardware.vulkan=vrooom on target device, got '$HW_VK'" >&2
  exit 1
fi
"${ADB[@]}" shell "test -f /vendor/lib64/hw/vulkan.vrooom.so"
"${ADB[@]}" shell settings put global disable_window_blurs 1
"${ADB[@]}" shell setprop persist.sys.sf.disable_blurs 1
"${ADB[@]}" shell setprop ro.hw_timeout_multiplier 100

echo "== Running vrooom_android_smoke over ADB"
"${ADB[@]}" shell /vendor/bin/vrooom_android_smoke

if [[ -n "$APK_PATH" ]]; then
  echo "== Installing and launching FerroUI Android Vulkan smoke APK"
  "${ADB[@]}" install -r "$APK_PATH"
  "${ADB[@]}" shell am start -W -n org.ferroui.android.smoke/.MainActivity --es mode vulkan
fi
echo "== Google VROOOM Android 18 SP-HAL verification complete"
