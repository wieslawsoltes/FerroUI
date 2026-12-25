#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Deploys and launches `FerroUI.Xbox.TestHost` on a Retail Xbox Series X|S console unlocked in
    Dev Mode using Microsoft's Xbox CLI (`xbox`) and PC Remote Tools (`xbconnect` / `xbapp`).
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$ConsoleIp,
    [string]$PackageDir = "artifacts/xbox-build/Release",
    [string]$Aumid = "FerroUI.Xbox.TestHost_1.0.0.0_x64__ferroui!Game"
)

$ErrorActionPreference = "Stop"
Write-Host "[FerroUI Xbox Deploy] Connecting to Retail Xbox Dev Mode console $ConsoleIp ..."

if (Get-Command xbox -ErrorAction SilentlyContinue) {
    xbox connect $ConsoleIp
    xbox deploy $PackageDir
    xbox launch $Aumid
} else {
    xbconnect $ConsoleIp
    xbapp deploy $PackageDir
    xbapp launch $Aumid
}

Write-Host "[FerroUI Xbox Deploy] Deployed and launched $Aumid"
