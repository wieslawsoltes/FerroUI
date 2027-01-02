#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Runs the headless UI sweep on PC DX12 or Retail Xbox Dev Mode, captures ProGPU 4K120 frame-time
    & VRAM telemetry JSON, and exports a deterministic Advanced Shader Delivery (SODB) archive for
    cloud PSDB precompilation.
#>
param(
    [string]$OutDir = "artifacts/xbox-telemetry",
    [string]$ConsoleIp = ""
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$reportPath = Join-Path $OutDir "perf-report.json"
$sodbPath = Join-Path $OutDir "ferroui-progpu.sodb"

if ($ConsoleIp -ne "") {
    Write-Host "[FerroUI Xbox Telemetry] Capturing remote report from $ConsoleIp ..."
    if (Get-Command xbox -ErrorAction SilentlyContinue) {
        xbox run FerroUI.Xbox.TestHost --export-sodb $sodbPath | Out-File -Encoding utf8 $reportPath
        if ($LASTEXITCODE -ne 0) { throw "xbox run failed with exit code $LASTEXITCODE" }
    } else {
        xbapp launch /console:$ConsoleIp FerroUI.Xbox.TestHost_1.0.0.0_x64__ferroui!Game
        if ($LASTEXITCODE -ne 0) { throw "xbapp launch failed with exit code $LASTEXITCODE" }
    }
} else {
    Write-Host "[FerroUI Xbox Telemetry] Running local PC DX12 sweep ..."
    $candidates = @(
        "artifacts/xbox-build/Release/FerroUI.Xbox.TestHost.exe",
        "artifacts/xbox-build/FerroUI.Xbox.TestHost.exe",
        "artifacts/xbox-build/FerroUI.Xbox.TestHost"
    )
    $exe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($exe) {
        & $exe --export-sodb $sodbPath | Out-File -Encoding utf8 $reportPath
        if ($LASTEXITCODE -ne 0) { throw "FerroUI.Xbox.TestHost failed with exit code $LASTEXITCODE" }
    } else {
        throw "FerroUI.Xbox.TestHost binary not found in artifacts/xbox-build; run scripts/xbox/build-gdk.ps1 first."
    }
}

Write-Host "[FerroUI Xbox Telemetry] Report path: $reportPath | SODB path: $sodbPath"
