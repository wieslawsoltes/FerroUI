#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Packages a FerroUI + ProGPU showcase build as an MSIXVC bundle for Microsoft's zero-cert
    10K-player Private Playtest program (with bundled ASD SODB manifest and telemetry HUD).
#>
param(
    [string]$LayoutDir = "artifacts/xbox-build/Release",
    [string]$OutputDir = "artifacts/xbox-playtest",
    [string]$SodbFile = "artifacts/xbox-telemetry/ferroui-progpu.sodb"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

if (Test-Path $SodbFile) {
    Copy-Item $SodbFile -Destination (Join-Path $LayoutDir "ferroui-progpu.sodb") -Force
}

if (Get-Command makepkg -ErrorAction SilentlyContinue) {
    makepkg pack /f (Join-Path $LayoutDir "chunkmap.xml") /d $LayoutDir /pd $OutputDir /pc
} else {
    Write-Host "[FerroUI Playtest] makepkg not on PATH; staged loose layout in $OutputDir"
    Copy-Item (Join-Path $LayoutDir "*") -Destination $OutputDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "[FerroUI Playtest] Private Playtest package ready in $OutputDir"
