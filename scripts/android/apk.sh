#!/bin/bash
# Builds an Android package (APK) of a FerroUI application with the tools of the SDK alone: cargo
# with the clang of the NDK, javac and d8 for the Java layer of the Android backend, aapt2 for the
# manifest, zipalign and apksigner. No Gradle (docs/porting/android-platform.md, section 9).
#
#   scripts/android/apk.sh smoke   [options]    the smoke application of ferroui-android
#   scripts/android/apk.sh inspector [options]  the VS Code Live App example
#   scripts/android/apk.sh catalog [options]    the ControlCatalog (samples/ControlCatalog.Android)
#   scripts/android/apk.sh safearea [options]   the SafeAreaDemo (samples/SafeAreaDemo.Android)
#   scripts/android/apk.sh sandbox [options]    the SingleProjectSandbox (samples/SingleProjectSandbox)
#
# Options:
#   --release           build with the release profile of cargo (default: the dev profile)
#   --profile NAME      build with the cargo profile NAME (dev, release, dist, ...): dist is the
#                       shipped build, with the per-package optimisation levels of Cargo.toml
#   --abi ABI           arm64-v8a (default), armeabi-v7a, or x86_64
#   --out DIR           where the package and the intermediate files go
#                       (default: $FERROUI_ANDROID_BUILD_DIR, else <cargo target directory>/android)
#   --no-strip          package the library with its symbol table
#   --no-cargo          package the library that is already built
#   --debugger          include the NDK LLDB server in a debuggable APK
#   --features LIST     cargo features of the build, for example ferroui-android/vulkan (the Vulkan
#                       rendering mode with the Skia binary that has Ganesh on Vulkan as well)
#
# An application of another cargo workspace (a repository with this one as a submodule,
# docs/apps.md): `package` with the library package of its Android host, built in the workspace of
# FERROUI_ANDROID_WORKSPACE (the target directory then defaults to its target/):
#
#   FERROUI_ANDROID_WORKSPACE=$PWD FerroUI/scripts/android/apk.sh package --package ember-android \
#       --label Ember --application-id org.ferroui.ember --permission android.permission.INTERNET
#
#   --package NAME           the package (a cdylib; the library is the name with - as _); the
#                            package is <out>/NAME-<abi>-<profile>.apk
#   --label LABEL            the label of the application (default: the package)
#   --application-id ID      the application id (default: org.ferroui.<package with - as .>)
#   --permission NAME        a permission of the manifest (repeatable)
#   --java-source-dir DIR    Java sources of an optional framework crate (repeatable)
#
# Environment: ANDROID_HOME (the SDK); CARGO_TARGET_DIR is honoured; FERROUI_ANDROID_DEBUG_KEYSTORE
# can share a debug signing key across output directories. See scripts/android/env.sh for
# the pinned versions of the NDK, the build tools and the platform. The native library is built with
# the stable Rust toolchain and its target (rustup target add aarch64-linux-android).
#
# The last line printed is "APK: <path>".
set -euo pipefail

usage() {
    sed -n '2,40p' "$0" | sed 's/^# \{0,1\}//'
}

app=""
profile="dev"
abi="arm64-v8a"
out=""
strip=1
run_cargo=1
debugger=0
features=""
no_default_features=0
host_package=""
package_label=""
package_id=""
package_permissions=()
extra_java_sources=()
while [ $# -gt 0 ]; do
    case "$1" in
        smoke|inspector|catalog|safearea|sandbox) app="$1" ;;
        package) app="$1" ;;
        --package) host_package="${2:?--package needs a value}"; shift ;;
        --label) package_label="${2:?--label needs a value}"; shift ;;
        --application-id) package_id="${2:?--application-id needs a value}"; shift ;;
        --permission) package_permissions+=("${2:?--permission needs a value}"); shift ;;
        --java-source-dir) extra_java_sources+=("${2:?--java-source-dir needs a value}"); shift ;;
        --release) profile="release" ;;
        --profile) profile="${2:?--profile needs a value}"; shift ;;
        --abi) abi="${2:?--abi needs a value}"; shift ;;
        --out) out="${2:?--out needs a value}"; shift ;;
        --no-strip) strip=0 ;;
        --no-cargo) run_cargo=0 ;;
        --no-default-features) no_default_features=1 ;;
        --debugger) debugger=1 ;;
        --features) features="${2:?--features needs a value}"; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done
if [ -z "$app" ]; then
    usage >&2
    exit 2
fi
if [ "$debugger" = 1 ] && [ "$profile" != dev ]; then
    echo "--debugger requires the debuggable dev profile" >&2
    exit 2
fi

repo="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=scripts/android/env.sh
. "$repo/scripts/android/env.sh"
# The cargo workspace of the application: this repository, or that of FERROUI_ANDROID_WORKSPACE.
workspace="$(cd "${FERROUI_ANDROID_WORKSPACE:-$repo}" && pwd)"

case "$abi" in
    arm64-v8a) target="aarch64-linux-android"; debugger_arch="aarch64" ;;
    armeabi-v7a) target="armv7-linux-androideabi"; debugger_arch="arm" ;;
    x86_64) target="x86_64-linux-android"; debugger_arch="x86_64" ;;
    *) echo "unknown ABI: $abi (arm64-v8a, armeabi-v7a, or x86_64)" >&2; exit 2 ;;
esac

# What is built and how the package names it.
permissions=""
case "$app" in
    smoke)
        cargo_args=(-p ferroui-android --example android_smoke)
        library="android_smoke"
        library_dir="examples"
        application_id="org.ferroui.smoke"
        label="FerroUI smoke"
        ;;
    inspector)
        cargo_args=(-p ferroui-android --example android_inspector --features inspector-example)
        library="android_inspector"
        library_dir="examples"
        application_id="org.ferroui.androidinspector"
        label="Service Review"
        permissions='    <uses-permission android:name="android.permission.INTERNET" />'
        ;;
    catalog)
        cargo_args=(-p control-catalog-android --lib)
        library="control_catalog_android"
        library_dir=""
        application_id="org.ferroui.controlcatalog"
        label="ControlCatalog"
        # The web view of the embed page loads a page of the network; the notification samples
        # post notifications (API 33).
        permissions='    <uses-permission android:name="android.permission.INTERNET" />'
        permissions+=$'\n''    <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />'
        extra_java_sources+=("$repo/src/FerroUI.Controls.WebView/java")
        extra_java_sources+=("$repo/src/FerroUI.Media.Android/java")
        ;;
    safearea)
        cargo_args=(-p safe-area-demo-android --lib)
        library="safe_area_demo_android"
        library_dir=""
        # `ApplicationId` and the label of the manifest of the reference's project.
        application_id="org.ferroui.safeareademo"
        label="SafeAreaDemo"
        # The permission the manifest of the reference states.
        permissions='    <uses-permission android:name="android.permission.INTERNET" />'
        ;;
    sandbox)
        # The package of the sample is the application and every entry point; its shared library
        # is the Android one.
        cargo_args=(-p single-project-sandbox --lib)
        library="single_project_sandbox"
        library_dir=""
        application_id="org.ferroui.singleprojectsandbox"
        label="SingleProjectSandbox.Android"
        # The permission the manifest of the reference states.
        permissions='    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />'
        ;;
    package)
        [ -n "$host_package" ] || { echo "package needs --package NAME" >&2; exit 2; }
        cargo_args=(-p "$host_package" --lib)
        library="${host_package//-/_}"
        library_dir=""
        application_id="${package_id:-org.ferroui.${host_package//-/.}}"
        label="${package_label:-$host_package}"
        # The files of the build are named after the package (<package>-<abi>-<profile>.apk).
        app="$host_package"
        for permission in ${package_permissions[@]+"${package_permissions[@]}"}; do
            [ -n "$permissions" ] && permissions+=$'\n'
            permissions+="    <uses-permission android:name=\"$permission\" />"
        done
        ;;
esac
min_sdk="$FERROUI_ANDROID_API"
target_sdk="${FERROUI_ANDROID_PLATFORM#android-}"

cargo_target_dir="${CARGO_TARGET_DIR:-$workspace/target}"
out="${out:-${FERROUI_ANDROID_BUILD_DIR:-$cargo_target_dir/android}}"
work="$out/$app-$abi"
case "$profile" in
    dev) profile_dir="debug"; profile_args=() ;;
    release) profile_dir="release"; profile_args=(--release) ;;
    *) profile_dir="$profile"; profile_args=(--profile "$profile") ;;
esac
if [ "$no_default_features" = 1 ]; then
    profile_args+=(--no-default-features)
fi
if [ -n "$features" ]; then
    profile_args+=(--features "$features")
fi

for tool in "$FERROUI_ANDROID_BUILD_TOOLS/aapt2" "$FERROUI_ANDROID_BUILD_TOOLS/d8" "$FERROUI_ANDROID_BUILD_TOOLS/zipalign" \
    "$FERROUI_ANDROID_BUILD_TOOLS/apksigner" "$FERROUI_ANDROID_JAR" "$FERROUI_ANDROID_TOOLCHAIN/llvm-strip"; do
    if [ ! -e "$tool" ]; then
        echo "missing: $tool" >&2
        echo "  sdkmanager --sdk_root=\"$ANDROID_HOME\" \"build-tools;$FERROUI_ANDROID_BUILD_TOOLS_VERSION\" \"platforms;$FERROUI_ANDROID_PLATFORM\" \"ndk;$FERROUI_ANDROID_NDK_VERSION\"" >&2
        exit 1
    fi
done
for tool in javac keytool zip; do
    command -v "$tool" >/dev/null || { echo "missing on the PATH: $tool" >&2; exit 1; }
done

rm -rf "$work"
mkdir -p "$work/classes" "$work/stage/lib/$abi"

# 1. The native library.
if [ "$run_cargo" = 1 ]; then
    echo "== cargo build ${cargo_args[*]} --target $target (${profile})"
    # The stable toolchain and the standard library as it is distributed for the target. Its
    # thread-local variables take a key of the C library each (the system has 128 for a process);
    # the framework keeps its own in one table per thread (ferro_thread_local!), so the library
    # needs a handful (docs/porting/android-platform.md, section 5.1).
    if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
        echo "the Rust target $target is not installed: rustup target add $target" >&2
        exit 1
    fi
    cargo_command=build
    linker_args=()
    if [ "$debugger" = 1 ]; then
        cargo_command=rustc
        linker_args+=(-- -Cdebuginfo=2 -Cstrip=none -Clink-arg=-Wl,--build-id=sha1)
    fi
    # rust-skia/skia-binaries does not publish prebuilt archives for armv7-linux-androideabi, so
    # expose ANDROID_NDK for armeabi-v7a builds when SKIA_BINARIES_URL is unset (zero-Skia builds
    # do not invoke skia-bindings; arm64-v8a and x86_64 stay strictly prebuilt-only).
    if [ "$abi" = "armeabi-v7a" ] && [ -z "${ANDROID_NDK:-}" ] && [ -z "${SKIA_BINARIES_URL:-}" ]; then
        export ANDROID_NDK="$FERROUI_ANDROID_NDK"
    fi
    (cd "$workspace" && "${FERROUI_CARGO:-cargo}" "$cargo_command" "${cargo_args[@]}" --target "$target" \
        ${profile_args[@]+"${profile_args[@]}"} ${linker_args[@]+"${linker_args[@]}"})
fi
built="$cargo_target_dir/$target/$profile_dir/${library_dir:+$library_dir/}lib$library.so"
if [ ! -f "$built" ]; then
    echo "the library was not built: $built" >&2
    exit 1
fi
# The keys of the C library the library takes for thread-local storage stay well under the 128 of
# a process (docs/porting/android-platform.md, section 5.1). Vello links rayon + wgpu-core +
# crossbeam + thread_local (~8 third-party keys beyond the Skia/ProGPU baseline of 18).
echo "== keys for thread-local storage"
tls_max_args=()
case ",$features," in
    *,vello,*) tls_max_args=(--max 28) ;;
esac
"$repo/scripts/android/tls-keys.sh" "$built" ${tls_max_args[@]+"${tls_max_args[@]}"}
if [ "$strip" = 1 ]; then
    "$FERROUI_ANDROID_TOOLCHAIN/llvm-strip" --strip-unneeded -o "$work/stage/lib/$abi/lib$library.so" "$built"
else
    cp "$built" "$work/stage/lib/$abi/lib$library.so"
fi
# Guardrail (#2487): never bundle Google VROOOM inside a retail Android APK (Android 12+
# untrusted_app SELinux policies reject mmap/mprotect(PROT_EXEC) anonymous JIT pages).
if find "$work/stage/lib" -type f \( -name 'vulkan.vrooom.so' -o -name 'libvulkan_vrooom.so' \) | grep -q .; then
    echo "error: refusing to bundle vulkan.vrooom.so / libvulkan_vrooom.so inside a retail Android APK (SELinux execmem; use AOSP /vendor/lib64/hw/vulkan.vrooom.so SP-HAL only)" >&2
    exit 1
fi
# The application library needs only Android system libraries.
needed="$("$FERROUI_ANDROID_TOOLCHAIN/llvm-readelf" -d "$work/stage/lib/$abi/lib$library.so" | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p' | tr '\n' ' ')"
for needed_library in $needed; do
    case "$needed_library" in
        libandroid.so|liblog.so|libEGL.so|libGLESv2.so|libGLESv3.so|libvulkan.so|libdl.so|libm.so|libc.so) ;;
        *) echo "lib$library.so needs $needed_library, which is not a library of the system (needed: $needed)" >&2; exit 1 ;;
    esac
done
# The library exports the one symbol the virtual machine looks for.
if ! "$FERROUI_ANDROID_TOOLCHAIN/llvm-nm" -D --defined-only "$work/stage/lib/$abi/lib$library.so" | grep -q ' JNI_OnLoad$'; then
    echo "lib$library.so does not export JNI_OnLoad (the application lacks ferroui_android::android_application!)" >&2
    exit 1
fi
if [ "$debugger" = 1 ]; then
    if ! "$FERROUI_ANDROID_TOOLCHAIN/llvm-readelf" -n "$built" | grep -q 'Build ID:'; then
        echo "the native library needs an ELF build ID for LLDB to match its symbols; rebuild with --debugger" >&2
        exit 1
    fi
    debugger_server="$("$FERROUI_ANDROID_TOOLCHAIN/clang" --print-resource-dir)/lib/linux/$debugger_arch/lldb-server"
    if [ ! -f "$debugger_server" ]; then echo "missing NDK LLDB server: $debugger_server" >&2; exit 1; fi
    "$FERROUI_ANDROID_TOOLCHAIN/llvm-strip" --strip-unneeded -o "$work/stage/lib/$abi/libferroui_lldb_server.so" "$debugger_server"
fi

# 2. The Java layer: classes, then one dex file.
echo "== javac, d8"
java_sources=()
while IFS= read -r file; do
    java_sources+=("$file")
done < <(find "$repo/src/Android/FerroUI.Android/java" -name '*.java' | sort)
for source_dir in ${extra_java_sources[@]+"${extra_java_sources[@]}"}; do
    if [ ! -d "$source_dir" ]; then echo "missing Java source directory: $source_dir" >&2; exit 1; fi
    while IFS= read -r file; do java_sources+=("$file"); done < <(find "$source_dir" -name '*.java' | sort)
done
javac -source 11 -target 11 -Xlint:all -Xlint:-options -Werror -classpath "$FERROUI_ANDROID_JAR" -d "$work/classes" "${java_sources[@]}"
class_files=()
while IFS= read -r file; do
    class_files+=("$file")
done < <(find "$work/classes" -name '*.class' | sort)
if [ "$profile" = "dev" ]; then d8_mode="--debug"; else d8_mode="--release"; fi
"$FERROUI_ANDROID_BUILD_TOOLS/d8" "$d8_mode" --min-api "$min_sdk" --lib "$FERROUI_ANDROID_JAR" --output "$work/stage" "${class_files[@]}"

# 3. The manifest, and the package that holds it.
cat > "$work/AndroidManifest.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="$application_id"
    android:versionCode="1"
    android:versionName="1.0">
    <uses-sdk android:minSdkVersion="$min_sdk" android:targetSdkVersion="$target_sdk" />
$permissions
    <application
        android:name="org.ferroui.android.FerroApplication"
        android:label="$label"
        android:hasCode="true"
        android:extractNativeLibs="true"
        android:enableOnBackInvokedCallback="true">
        <meta-data android:name="org.ferroui.android.library" android:value="$library" />
        <provider
            android:name="org.ferroui.android.FerroShareProvider"
            android:authorities="$application_id.ferroui.share"
            android:exported="false"
            android:grantUriPermissions="true" />
        <receiver
            android:name="org.ferroui.android.NotificationReceiver"
            android:exported="false" />
        <activity
            android:name="org.ferroui.android.FerroMainActivity"
            android:exported="true"
            android:configChanges="orientation|screenSize|uiMode"
            android:theme="@android:style/Theme.DeviceDefault.NoActionBar">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
EOF
echo "== aapt2 link"
aapt_args=(link -o "$work/unaligned.apk" --manifest "$work/AndroidManifest.xml" -I "$FERROUI_ANDROID_JAR"
    --min-sdk-version "$min_sdk" --target-sdk-version "$target_sdk" --version-code 1 --version-name 1.0)
if [ "$profile" = "dev" ]; then
    # Debuggable: the emulator scripts read and write the files of the application with run-as.
    aapt_args+=(--debug-mode)
fi
"$FERROUI_ANDROID_BUILD_TOOLS/aapt2" "${aapt_args[@]}"

# 4. The code, aligned and signed.
(cd "$work/stage" && zip -q -r "$work/unaligned.apk" classes.dex lib)
apk="$out/$app-$abi-$profile_dir.apk"
rm -f "$apk"
"$FERROUI_ANDROID_BUILD_TOOLS/zipalign" -f 4 "$work/unaligned.apk" "$apk"

keystore="${FERROUI_ANDROID_DEBUG_KEYSTORE:-$out/debug.keystore}"
if [ ! -f "$keystore" ]; then
    (
        signing_parent="$(dirname "$keystore")"
        mkdir -p "$signing_parent"
        signing_stage="$(mktemp -d "$signing_parent/.ferroui-android-key.XXXXXX")"
        trap 'rm -rf -- "$signing_stage"' EXIT
        keytool -genkeypair -keystore "$signing_stage/debug.keystore" -storepass android -keypass android -alias androiddebugkey \
            -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
        ln "$signing_stage/debug.keystore" "$keystore" 2>/dev/null || test -f "$keystore"
    )
fi
"$FERROUI_ANDROID_BUILD_TOOLS/apksigner" sign --ks "$keystore" --ks-pass pass:android --key-pass pass:android \
    --ks-key-alias androiddebugkey "$apk"
"$FERROUI_ANDROID_BUILD_TOOLS/apksigner" verify "$apk"

echo "application id: $application_id"
echo "activity:       $application_id/org.ferroui.android.FerroMainActivity"
echo "library:        lib$library.so ($(du -h "$work/stage/lib/$abi/lib$library.so" | cut -f1 | tr -d ' ')), ABI $abi, API $min_sdk to $target_sdk"
echo "size:           $(du -h "$apk" | cut -f1 | tr -d ' ')"
echo "APK: $apk"
