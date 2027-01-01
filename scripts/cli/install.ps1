# Installs the prebuilt `ferroui.exe` CLI binary on Windows with SHA-256 verification.
#
#   irm https://raw.githubusercontent.com/wieslawsoltes/FerroUI/main/scripts/cli/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = if ($env:FERROUI_REPO) { $env:FERROUI_REPO } else { "wieslawsoltes/FerroUI" }
$Version = if ($env:FERROUI_VERSION) { $env:FERROUI_VERSION } else { "latest" }
$InstallDir = if ($env:FERROUI_INSTALL_DIR) { $env:FERROUI_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "FerroUI\bin" }

$Arch = if ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq "Arm64") { "aarch64" } else { "x86_64" }
$Target = "$Arch-pc-windows-msvc"
$Asset = "ferroui-$Target.zip"
$ShaAsset = "$Asset.sha256"

if ($Version -eq "latest") {
    $BaseUrl = "https://github.com/$Repo/releases/latest/download"
} else {
    $BaseUrl = "https://github.com/$Repo/releases/download/$Version"
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("ferroui-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    $ArchivePath = Join-Path $TmpDir $Asset
    $ShaPath = Join-Path $TmpDir $ShaAsset

    Write-Host "Downloading $Asset from $BaseUrl..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $ArchivePath
    Invoke-WebRequest -Uri "$BaseUrl/$ShaAsset" -OutFile $ShaPath

    $ExpectedSha = ((Get-Content $ShaPath -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $ActualSha = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualSha -ne $ExpectedSha) {
        throw "SHA-256 verification failed (expected $ExpectedSha, got $ActualSha)"
    }

    Expand-Archive -Path $ArchivePath -DestinationPath $TmpDir -Force
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Copy-Item -Path (Join-Path $TmpDir "ferroui.exe") -Destination (Join-Path $InstallDir "ferroui.exe") -Force

    Write-Host "Installed ferroui.exe to $InstallDir\ferroui.exe"
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$InstallDir*") {
        Write-Host "Add $InstallDir to your user PATH to run 'ferroui' from any terminal."
    }
    & (Join-Path $InstallDir "ferroui.exe") --version
} finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
