#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SKIA_ROOT="$REPO_ROOT/bindings/skia"
CONFIG="${FERRO_CONFIG:-Release}"
VERSION="${FERRO_SKIA_PACKAGE_VERSION:-3.119.4-ferroui.1}"
OUT_DIR="${1:-$SKIA_ROOT/artifacts/nuget}"
NATIVE_PROFILE="${FERRO_NATIVE_PROFILE:-release-unwind}"
DOTNET_BIN="${DOTNET_BIN:-dotnet}"

mkdir -p "$OUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

echo "[FerroUI.SkiaSharp] Building managed assemblies ($CONFIG)..."
"$DOTNET_BIN" build "$SKIA_ROOT/src/SkiaSharp/SkiaSharp.csproj" -c "$CONFIG" -v minimal --nologo

NATIVE_SO="$REPO_ROOT/target/$NATIVE_PROFILE/libferroui_skia_capi.so"
NATIVE_A="$REPO_ROOT/target/$NATIVE_PROFILE/libferroui_skia_capi.a"
echo "[FerroUI.SkiaSharp] Building native crate ferroui-skia-capi ($NATIVE_PROFILE)..."
CARGO_ARGS=(build --locked -p ferroui-skia-capi --manifest-path "$REPO_ROOT/Cargo.toml")
if [[ "$NATIVE_PROFILE" == "release" ]]; then
  CARGO_ARGS+=(--release)
elif [[ "$NATIVE_PROFILE" != "debug" ]]; then
  CARGO_ARGS+=(--profile "$NATIVE_PROFILE")
fi
cargo "${CARGO_ARGS[@]}"

# Strip a copy of the release shared library for lean NuGet payload
STAGED_SO="$WORK_DIR/libferroui_skia_capi.so"
cp "$NATIVE_SO" "$STAGED_SO"
if command -v strip >/dev/null 2>&1 && [[ "$NATIVE_PROFILE" != "debug" ]]; then
  strip --strip-unneeded "$STAGED_SO" || true
fi

emit_bait_switch_entries() {
  local asm="$1"
  local lib_dll="$SKIA_ROOT/src/$asm/bin/$CONFIG/net11.0/$asm.dll"
  local ref_dll="$SKIA_ROOT/src/$asm/bin/$CONFIG/net11.0/ref/$asm.dll"
  echo "    <file src=\"$ref_dll\" target=\"ref/net11.0/$asm.dll\" />"
  echo "    <file src=\"$lib_dll\" target=\"lib/net11.0/$asm.dll\" />"
  for rid in linux-x64 win-x64 osx-arm64; do
    echo "    <file src=\"$lib_dll\" target=\"runtimes/$rid/lib/net11.0/$asm.dll\" />"
  done
}

pack_nuspec() {
  local nuspec="$1"
  "$DOTNET_BIN" pack "$SKIA_ROOT/packages/PackHost.csproj" \
    -c "$CONFIG" \
    -p:NuspecFile="$nuspec" \
    -o "$OUT_DIR" \
    -v quiet --nologo
}

# 1. FerroUI.SkiaSharp.Native.linux-x64
cat > "$WORK_DIR/FerroUI.SkiaSharp.Native.linux-x64.nuspec" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>FerroUI.SkiaSharp.Native.linux-x64</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>Native FerroUI Skia shared-memory C ABI runtime (libferroui_skia_capi.so) built from FerroUI's own Skia build for linux-x64.</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
  </metadata>
  <files>
    <file src="$STAGED_SO" target="runtimes/linux-x64/native/libferroui_skia_capi.so" />
$(if [[ "${FERRO_INCLUDE_STATIC_LIB:-0}" == "1" && -f "$NATIVE_A" ]]; then echo "    <file src=\"$NATIVE_A\" target=\"runtimes/linux-x64/native/libferroui_skia_capi.a\" />"; fi)
  </files>
</package>
EOF
pack_nuspec "$WORK_DIR/FerroUI.SkiaSharp.Native.linux-x64.nuspec"

# 2. FerroUI.SkiaSharp (100% API & binary-compatible bait-and-switch SkiaSharp 3.119.4 drop-in)
{
  cat <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>FerroUI.SkiaSharp</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>100% API- and binary-compatible SkiaSharp 3.119.4 drop-in for .NET 11 backed by FerroUI's optimized shared-memory Skia C ABI (FerroSkiaRing) with zero-copy Avalonia.Skia ISkiaSharpApiLeaseFeature integration and zero libSkiaSharp dependency.</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
    <dependencies>
      <group targetFramework="net11.0">
        <dependency id="FerroUI.SkiaSharp.Native.linux-x64" version="$VERSION" />
      </group>
    </dependencies>
  </metadata>
  <files>
EOF
  emit_bait_switch_entries "FerroUI.SkiaSharp.Interop"
  emit_bait_switch_entries "SkiaSharp"
  cat <<EOF
    <file src="$SKIA_ROOT/packages/buildTransitive/FerroUI.SkiaSharp.props" target="buildTransitive/FerroUI.SkiaSharp.props" />
    <file src="$SKIA_ROOT/packages/buildTransitive/FerroUI.SkiaSharp.targets" target="buildTransitive/FerroUI.SkiaSharp.targets" />
    <file src="$SKIA_ROOT/packages/buildTransitive/FerroUI.SkiaSharp.props" target="build/FerroUI.SkiaSharp.props" />
    <file src="$SKIA_ROOT/packages/buildTransitive/FerroUI.SkiaSharp.targets" target="build/FerroUI.SkiaSharp.targets" />
  </files>
</package>
EOF
} > "$WORK_DIR/FerroUI.SkiaSharp.nuspec"
pack_nuspec "$WORK_DIR/FerroUI.SkiaSharp.nuspec"

echo "[FerroUI.SkiaSharp] Packed NuGet suite to $OUT_DIR:"
ls -lh "$OUT_DIR"/FerroUI.SkiaSharp*.nupkg
