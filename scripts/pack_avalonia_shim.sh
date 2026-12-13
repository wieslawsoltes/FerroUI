#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AVALONIA_ROOT="$REPO_ROOT/bindings/avalonia"
CONFIG="${FERRO_CONFIG:-Release}"
VERSION="${FERRO_PACKAGE_VERSION:-12.2.1-ferroui.1}"
OUT_DIR="${1:-$AVALONIA_ROOT/artifacts/nuget}"
NATIVE_PROFILE="${FERRO_NATIVE_PROFILE:-release-unwind}"
NATIVE_FEATURES="${FERRO_NATIVE_FEATURES:-all-linux}"
DOTNET_BIN="${DOTNET_BIN:-dotnet}"

mkdir -p "$OUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

echo "[FerroUI.Avalonia] Building managed solution ($CONFIG)..."
"$DOTNET_BIN" build "$AVALONIA_ROOT/FerroUI.Avalonia.slnx" -c "$CONFIG" -v minimal --nologo

NATIVE_SO="$REPO_ROOT/target/$NATIVE_PROFILE/libferroui_avalonia.so"
NATIVE_A="$REPO_ROOT/target/$NATIVE_PROFILE/libferroui_avalonia.a"
echo "[FerroUI.Avalonia] Building native crate ferroui-avalonia-native ($NATIVE_PROFILE, features=$NATIVE_FEATURES)..."
CARGO_ARGS=(build --locked -p ferroui-avalonia-native --manifest-path "$REPO_ROOT/Cargo.toml")
if [[ -n "$NATIVE_FEATURES" ]]; then
  CARGO_ARGS+=(--features "$NATIVE_FEATURES")
fi
if [[ "$NATIVE_PROFILE" == "release" ]]; then
  CARGO_ARGS+=(--release)
elif [[ "$NATIVE_PROFILE" != "debug" ]]; then
  CARGO_ARGS+=(--profile "$NATIVE_PROFILE")
fi
cargo "${CARGO_ARGS[@]}"

# Strip a copy of the release shared library for lean NuGet payload
STAGED_SO="$WORK_DIR/libferroui_avalonia.so"
cp "$NATIVE_SO" "$STAGED_SO"
if command -v strip >/dev/null 2>&1 && [[ "$NATIVE_PROFILE" != "debug" ]]; then
  strip --strip-unneeded "$STAGED_SO" || true
fi

emit_bait_switch_entries() {
  local asm="$1"
  local include_rids="${2:-true}"
  local lib_dll="$AVALONIA_ROOT/src/$asm/bin/$CONFIG/net11.0/$asm.dll"
  local ref_dll="$AVALONIA_ROOT/src/$asm/bin/$CONFIG/net11.0/ref/$asm.dll"
  echo "    <file src=\"$ref_dll\" target=\"ref/net11.0/$asm.dll\" />"
  echo "    <file src=\"$lib_dll\" target=\"lib/net11.0/$asm.dll\" />"
  if [[ "$include_rids" == "true" ]]; then
    for rid in linux-x64 win-x64 osx-arm64; do
      echo "    <file src=\"$lib_dll\" target=\"runtimes/$rid/lib/net11.0/$asm.dll\" />"
    done
  fi
}

pack_nuspec() {
  local nuspec="$1"
  "$DOTNET_BIN" pack "$AVALONIA_ROOT/packages/PackHost.csproj" \
    -c "$CONFIG" \
    -p:NuspecFile="$nuspec" \
    -o "$OUT_DIR" \
    -v quiet --nologo
}

# 1. FerroUI.Avalonia.Native.linux-x64
cat > "$WORK_DIR/FerroUI.Avalonia.Native.linux-x64.nuspec" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>FerroUI.Avalonia.Native.linux-x64</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>Native FerroUI shared-memory C ABI runtime (Skia, Vello, X11 Desktop, Headless, Fluent/Simple themes, Inter fonts, ColorPicker) for linux-x64.</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
  </metadata>
  <files>
    <file src="$STAGED_SO" target="runtimes/linux-x64/native/libferroui_avalonia.so" />
$(if [[ "${FERRO_INCLUDE_STATIC_LIB:-0}" == "1" && -f "$NATIVE_A" ]]; then echo "    <file src=\"$NATIVE_A\" target=\"runtimes/linux-x64/native/libferroui_avalonia.a\" />"; fi)
  </files>
</package>
EOF
pack_nuspec "$WORK_DIR/FerroUI.Avalonia.Native.linux-x64.nuspec"

# 2. FerroUI.Avalonia (core bait-and-switch suite)
CORE_ASMS=(
  FerroUI.Avalonia.Interop
  Avalonia.MicroCom
  Avalonia.Remote.Protocol
  Avalonia.Base
  Avalonia.Controls
  Avalonia.Markup
  Avalonia.Markup.Xaml
  Avalonia.Dialogs
  Avalonia.DesignerSupport
  Avalonia.Metal
  Avalonia.OpenGL
  Avalonia.Vulkan
  Avalonia
)
{
  cat <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>FerroUI.Avalonia</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>100% binary- and API-compatible Avalonia 12.2.1 shim for .NET 11 powered by FerroUI's shared-memory Rust C ABI (bait-and-switch packaging).</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
    <dependencies>
      <group targetFramework="net11.0">
        <dependency id="MicroCom.Runtime" version="0.11.7" />
      </group>
    </dependencies>
  </metadata>
  <files>
EOF
  for a in "${CORE_ASMS[@]}"; do
    emit_bait_switch_entries "$a" true
  done
  cat <<EOF
    <file src="$AVALONIA_ROOT/tools/FerroUI.Avalonia.Generators/bin/$CONFIG/netstandard2.0/FerroUI.Avalonia.Generators.dll" target="analyzers/dotnet/cs/FerroUI.Avalonia.Generators.dll" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.props" target="buildTransitive/FerroUI.Avalonia.props" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.targets" target="buildTransitive/FerroUI.Avalonia.targets" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.Deploy.targets" target="buildTransitive/FerroUI.Avalonia.Deploy.targets" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.props" target="build/FerroUI.Avalonia.props" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.targets" target="build/FerroUI.Avalonia.targets" />
    <file src="$AVALONIA_ROOT/packages/buildTransitive/FerroUI.Avalonia.Deploy.targets" target="build/FerroUI.Avalonia.Deploy.targets" />
  </files>
</package>
EOF
} > "$WORK_DIR/FerroUI.Avalonia.nuspec"
pack_nuspec "$WORK_DIR/FerroUI.Avalonia.nuspec"

# 3. FerroUI.Avalonia.Desktop
SKIA_VERSION="${FERRO_SKIA_PACKAGE_VERSION:-3.119.4-ferroui.1}"
FERRO_CONFIG="$CONFIG" FERRO_NATIVE_PROFILE="$NATIVE_PROFILE" FERRO_SKIA_PACKAGE_VERSION="$SKIA_VERSION" DOTNET_BIN="$DOTNET_BIN" \
  bash "$REPO_ROOT/scripts/pack_skiasharp_shim.sh" "$OUT_DIR"

DESKTOP_ASMS=(
  Avalonia.HarfBuzz
  Avalonia.Skia
  Avalonia.FreeDesktop
  Avalonia.FreeDesktop.AtSpi
  Avalonia.X11
  Avalonia.Wayland
  Avalonia.Win32.Automation
  Avalonia.Win32
  Avalonia.Native
  Avalonia.LinuxFramebuffer
  Avalonia.Browser
  Avalonia.Desktop
)
{
  cat <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>FerroUI.Avalonia.Desktop</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>Desktop windowing and rendering backends (X11, Wayland, Win32, macOS Native, LinuxFramebuffer, Browser, Skia, HarfBuzz) for FerroUI.Avalonia on .NET 11 with unified FerroUI.SkiaSharp custom draw support (zero upstream libSkiaSharp).</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
    <dependencies>
      <group targetFramework="net11.0">
        <dependency id="FerroUI.Avalonia" version="$VERSION" />
        <dependency id="FerroUI.Avalonia.Native.linux-x64" version="$VERSION" />
        <dependency id="FerroUI.SkiaSharp" version="$SKIA_VERSION" />
        <dependency id="Tmds.DBus.Protocol" version="0.94.1" />
      </group>
    </dependencies>
  </metadata>
  <files>
EOF
  for a in "${DESKTOP_ASMS[@]}"; do
    emit_bait_switch_entries "$a" true
  done
  echo "  </files>"
  echo "</package>"
} > "$WORK_DIR/FerroUI.Avalonia.Desktop.nuspec"
pack_nuspec "$WORK_DIR/FerroUI.Avalonia.Desktop.nuspec"

# Helper for single-assembly bait-and-switch satellite packages
pack_satellite() {
  local pkg_id="$1"
  local asm="$2"
  local desc="$3"
  local with_native="${4:-false}"
  {
    cat <<EOF
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>$pkg_id</id>
    <version>$VERSION</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <description>$desc</description>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
    <dependencies>
      <group targetFramework="net11.0">
        <dependency id="FerroUI.Avalonia" version="$VERSION" />
$(if [[ "$with_native" == "true" ]]; then echo "        <dependency id=\"FerroUI.Avalonia.Native.linux-x64\" version=\"$VERSION\" />"; fi)
      </group>
    </dependencies>
  </metadata>
  <files>
EOF
    emit_bait_switch_entries "$asm" true
    echo "  </files>"
    echo "</package>"
  } > "$WORK_DIR/$pkg_id.nuspec"
  pack_nuspec "$WORK_DIR/$pkg_id.nuspec"
}

pack_satellite "FerroUI.Avalonia.Headless" "Avalonia.Headless" "Headless windowing, zero-copy shared-memory framebuffer capture, and input testing for FerroUI.Avalonia." true
pack_satellite "FerroUI.Avalonia.Themes.Fluent" "Avalonia.Themes.Fluent" "Fluent theme for FerroUI.Avalonia backed by native ferroui-themes-fluent." false
pack_satellite "FerroUI.Avalonia.Themes.Simple" "Avalonia.Themes.Simple" "Simple theme for FerroUI.Avalonia backed by native ferroui-themes-simple." false
pack_satellite "FerroUI.Avalonia.Themes.Extras" "FerroUI.Avalonia.Themes.Extras" "Additional FerroUI native themes (WinUI 3, Material Design, macOS) for FerroUI.Avalonia." false
pack_satellite "FerroUI.Avalonia.Fonts.Inter" "Avalonia.Fonts.Inter" "Embedded Inter font family for FerroUI.Avalonia." false
pack_satellite "FerroUI.Avalonia.Controls.ColorPicker" "Avalonia.Controls.ColorPicker" "ColorPicker, ColorView, ColorSpectrum, and ColorSlider controls for FerroUI.Avalonia." false
pack_satellite "FerroUI.Avalonia.Backends" "FerroUI.Avalonia.Backends" "Direct AppBuilder access to all 12 FerroUI windowing backends and 13 rendering backends (Vello CPU/Hybrid/GPU, ProGPU, ProGPU.Rust, Skia, Quartz, Direct2D, Vulkan, Metal, OpenGL)." true
pack_satellite "FerroUI.Avalonia.Crates" "FerroUI.Avalonia.Crates" "Complete .NET 11 access to all 184 FerroUI Rust workspace crates (11,391 public types, 29,969 public functions)." true

echo "[FerroUI.Avalonia] Packed NuGet suite to $OUT_DIR:"
ls -lh "$OUT_DIR"/*.nupkg
