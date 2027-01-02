#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Builds FerroUI C ABI (`engine-host`), cooks static DXIL SM 6.6 shaders (Mesa ACO tuned),
    and builds `FerroUI.Xbox.TestHost` for Windows PC GDK or Xbox Series X|S GDKX.
#>
param(
    [ValidateSet("Gaming.Desktop.x64", "Gaming.Xbox.Scarlett.x64")]
    [string]$Platform = "Gaming.Xbox.Scarlett.x64",
    [ValidateSet("Debug", "Release")]
    [string]$Configuration = "Release",
    [string]$BuildDir = "artifacts/xbox-build"
)

$ErrorActionPreference = "Stop"
Write-Host "[FerroUI Xbox GDK] Building platform=$Platform config=$Configuration ..."

$cargoArgs = @("build", "-p", "ferroui-capi", "--features", "desktop,engine-host")
if ($Configuration -eq "Release") {
    $cargoArgs += "--release"
}
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) {
    throw "cargo build ferroui-capi failed with exit code $LASTEXITCODE"
}

$targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$profileDir = if ($Configuration -eq "Release") { "release" } else { "debug" }
$capiLibDir = Join-Path $targetRoot $profileDir

$isGdkx = if ($Platform -eq "Gaming.Xbox.Scarlett.x64") { "ON" } else { "OFF" }
cmake -S samples/Gaming/FerroUI.Xbox.TestHost -B $BuildDir -DFERROUI_XBOX_GDKX=$isGdkx -DFERROUI_CAPI_LIB_DIR="$capiLibDir"
if ($LASTEXITCODE -ne 0) {
    throw "cmake configure failed with exit code $LASTEXITCODE"
}
cmake --build $BuildDir --config $Configuration
if ($LASTEXITCODE -ne 0) {
    throw "cmake build failed with exit code $LASTEXITCODE"
}

Write-Host "[FerroUI Xbox GDK] Build complete in $BuildDir"
