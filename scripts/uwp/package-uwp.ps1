<#
.SYNOPSIS
Packages and signs a UWP / Xbox MSIX bundle for ControlCatalog.Xbox from a built Windows binary.

.EXAMPLE
.\scripts\uwp\package-uwp.ps1 `
  -ExePath target\x86_64-pc-windows-msvc\xbox-test\control-catalog-xbox.exe `
  -ManifestPath samples\ControlCatalog.Xbox\AppxManifest.xml `
  -OutputDirectory out\control-catalog-xbox
#>
param(
    [Parameter(Mandatory)][string]$ExePath,
    [Parameter(Mandatory)][string]$ManifestPath,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$Version = '0.7.0.0',
    [switch]$DebugServer,
    [switch]$SkipSign
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $ExePath)) {
    throw "Executable not found: $ExePath"
}
if (-not (Test-Path $ManifestPath)) {
    throw "Manifest not found: $ManifestPath"
}

$sdkRoot = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$sdk = Get-ChildItem $sdkRoot -Directory -ErrorAction SilentlyContinue |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64\makeappx.exe') } |
    Sort-Object Name -Descending |
    Select-Object -First 1
if (-not $sdk) {
    throw "Windows 10/11 SDK with x64\makeappx.exe not found under $sdkRoot"
}

$makeappx = Join-Path $sdk.FullName 'x64\makeappx.exe'
$signtool = Join-Path $sdk.FullName 'x64\signtool.exe'

$stage = Join-Path $OutputDirectory 'stage'
if (Test-Path $stage) {
    Remove-Item -Recurse -Force $stage
}
New-Item -ItemType Directory -Force $stage | Out-Null
New-Item -ItemType Directory -Force (Join-Path $stage 'Assets') | Out-Null

Copy-Item -Path $ExePath -Destination (Join-Path $stage (Split-Path $ExePath -Leaf))

[xml]$manifest = Get-Content -Path $ManifestPath
$manifest.Package.Identity.SetAttribute('Version', $Version)
if ($DebugServer) {
    $rescapNs = 'http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities'
    $manifest.Package.SetAttribute('xmlns:rescap', $rescapNs)
    $ignorable = $manifest.Package.GetAttribute('IgnorableNamespaces')
    if ($ignorable -notmatch '\brescap\b') {
        $manifest.Package.SetAttribute('IgnorableNamespaces', ($ignorable + ' rescap').Trim())
    }
    $ns = $manifest.Package.NamespaceURI
    $caps = $manifest.Package.Capabilities
    if (-not $caps) {
        $caps = $manifest.CreateElement('Capabilities', $ns)
        $manifest.Package.AppendChild($caps) | Out-Null
    }
    $privNet = $manifest.CreateElement('Capability', $ns)
    $privNet.SetAttribute('Name', 'privateNetworkClientServer')
    $caps.AppendChild($privNet) | Out-Null
    $inj = $manifest.CreateElement('rescap:Capability', $rescapNs)
    $inj.SetAttribute('Name', 'inputInjectionBrokered')
    $caps.AppendChild($inj) | Out-Null
}
$manifest.Save((Join-Path $stage 'AppxManifest.xml'))

$python = Get-Command python3 -ErrorAction SilentlyContinue
if (-not $python) { $python = Get-Command python -ErrorAction SilentlyContinue }
if (-not $python) { throw 'Python 3 is required to generate MSIX logo assets (scripts/uwp/make-logos.py)' }
& $python.Source (Join-Path $PSScriptRoot 'make-logos.py') (Join-Path $stage 'Assets')
if ($LASTEXITCODE -ne 0) { throw 'make-logos.py failed' }

$identity = $manifest.Package.Identity.Name
$publisher = $manifest.Package.Identity.Publisher
$msix = Join-Path $OutputDirectory "${identity}_${Version}_x64.msix"

& $makeappx pack /d $stage /p $msix /o
if ($LASTEXITCODE -ne 0) { throw 'makeappx pack failed' }

if (-not $SkipSign) {
    $cert = New-SelfSignedCertificate `
        -Type Custom `
        -Subject $publisher `
        -KeyUsage DigitalSignature `
        -FriendlyName $identity `
        -CertStoreLocation 'Cert:\CurrentUser\My' `
        -NotAfter (Get-Date).AddYears(1) `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    $cerPath = Join-Path $OutputDirectory "$identity.cer"
    Export-Certificate -Cert $cert -FilePath $cerPath | Out-Null
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint /s My $msix
    if ($LASTEXITCODE -ne 0) { throw 'signtool sign failed' }
    Write-Output "Signed MSIX: $msix (certificate: $cerPath)"
} else {
    Write-Output "Packaged unsigned MSIX: $msix"
}
