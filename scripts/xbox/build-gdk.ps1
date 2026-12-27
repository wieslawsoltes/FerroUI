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

$cargoProfile = if ($Configuration -eq "Release") { "--release" } else { "" }
cargo build -p ferroui-capi --features "desktop,engine-host" $cargoProfile

$isGdkx = if ($Platform -eq "Gaming.Xbox.Scarlett.x64") { "ON" } else { "OFF" }
cmake -S samples/Gaming/FerroUI.Xbox.TestHost -B $BuildDir -DFERROUI_XBOX_GDKX=$isGdkx
cmake --build $BuildDir --config $Configuration

Write-Host "[FerroUI Xbox GDK] Build complete in $BuildDir"
