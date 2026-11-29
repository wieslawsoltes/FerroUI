param([Parameter(Mandatory)][string] $Directory)

$ErrorActionPreference = 'Stop'
$version = '2026.3.1'
New-Item -ItemType Directory -Path $Directory | Out-Null
$archive = Join-Path $Directory "nvda_$version.exe"
$portable = Join-Path $Directory 'portable'
try {
    Invoke-WebRequest -Uri "https://download.nvaccess.org/releases/$version/nvda_$version.exe" -OutFile $archive
    $signature = Get-AuthenticodeSignature -LiteralPath $archive
    if ($signature.Status -ne 'Valid' -or
        $signature.SignerCertificate.GetNameInfo('SimpleName', $false) -ne 'NV Access Limited') {
        throw "NVDA $version could not be verified as a signed NV Access release. $($signature.Status)"
    }
    $launcher = Start-Process -FilePath $archive -ArgumentList @(
        '--minimal', '--no-sr-flag', '--create-portable-silent', "--portable-path=`"$portable`""
    ) -Wait -PassThru
    $executable = Join-Path $portable 'nvda.exe'
    if ($launcher.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $executable -PathType Leaf)) {
        throw "NVDA $version did not create a portable copy. Exit code $($launcher.ExitCode)."
    }
    $executable
}
finally {
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive }
}
