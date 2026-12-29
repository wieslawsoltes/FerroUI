<#
The import audit of the Xbox package (docs/porting/uwp-xbox.md, section 5): runs `dumpbin /imports` on
the executable and every DLL of the package folder, writes the whole output and a list of the imported
libraries and functions to -OutputDirectory, prints a short summary of the libraries, and flags the
libraries of the desktop that an Xbox may not have.

    ./scripts/uwp/audit-imports.ps1 -PackageDirectory <folder> -OutputDirectory <folder>

Flagged: opengl32, gdi32, usp10, fontsub, the desktop C runtime (vcruntime140, msvcp140) and the
universal C runtime's api-ms-win-crt-* sets. d3dcompiler_* is listed too (it is on the console). A
flagged library that is delay-loaded (the sample's build.rs) is loaded only if it is called. The audit
never fails the job: the console run decides.
#>
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutputDirectory | Out-Null

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -property installationPath
$dumpbin = Get-ChildItem "$vs\VC\Tools\MSVC" -Recurse -Filter dumpbin.exe |
    Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1
if (-not $dumpbin) {
    Write-Output 'IMPORTS: NOT RUN - dumpbin.exe was not found.'
    exit 0
}

$flaggedPatterns = @('^opengl32\.dll$', '^gdi32\.dll$', '^usp10\.dll$', '^fontsub\.dll$', '^vcruntime140.*\.dll$',
    '^msvcp140.*\.dll$', '^api-ms-win-crt-.*\.dll$')
$binaries = Get-ChildItem $PackageDirectory -Recurse -Include *.exe, *.dll
$raw = Join-Path $OutputDirectory 'imports-dumpbin.txt'
$list = Join-Path $OutputDirectory 'imports.txt'
$summaryFile = Join-Path $OutputDirectory 'imports-summary.txt'
Remove-Item $raw, $list, $summaryFile -ErrorAction SilentlyContinue
$summary = [System.Collections.Generic.List[string]]::new()

foreach ($binary in $binaries) {
    $relative = $binary.FullName.Substring((Resolve-Path $PackageDirectory).Path.Length).TrimStart('\', '/')
    $output = & $dumpbin.FullName /nologo /imports $binary.FullName
    "===== $relative =====" | Add-Content $raw
    $output | Add-Content $raw

    # Each library line is indented by four spaces under a header that says whether the section is
    # of the imports loaded with the process or of the delay-loaded ones; each function line of a
    # library ends with its name after the hint.
    $section = ''
    $library = $null
    $libraries = [ordered]@{}
    foreach ($line in $output) {
        if ($line -match 'Section contains the following delay load imports') { $section = 'delay'; $library = $null; continue }
        if ($line -match 'Section contains the following imports') { $section = 'load'; $library = $null; continue }
        if ($line -match '^\s*Summary\s*$') { $section = ''; $library = $null; continue }
        if (-not $section) { continue }
        if ($line -match '^    (\S+\.(dll|DLL|exe|EXE))\s*$') {
            $library = $Matches[1].ToLowerInvariant()
            if (-not $libraries.Contains($library)) {
                $libraries[$library] = [pscustomobject]@{ Name = $library; Delay = ($section -eq 'delay'); Functions = [System.Collections.Generic.List[string]]::new() }
            }
            continue
        }
        # A function of the imports loaded with the process: the hint and the name. A delay-loaded one:
        # the address of its thunk, the hint and the name (the header lines of a delay-loaded library
        # have one number and words).
        $function = if ($section -eq 'delay') { '^\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(\S+)\s*$' } else { '^\s+[0-9A-Fa-f]+\s+(\S+)\s*$' }
        if ($library -and $line -match $function) {
            $libraries[$library].Functions.Add($Matches[1])
        } elseif ($library -and $line -match '^\s+(?:[0-9A-Fa-f]+\s+)?Ordinal\s+(\d+)\s*$') {
            $libraries[$library].Functions.Add("#$($Matches[1])")
        }
    }

    "===== $relative =====" | Add-Content $list
    foreach ($entry in $libraries.Values) {
        $kind = if ($entry.Delay) { 'delay-loaded' } else { 'loaded with the process' }
        "$($entry.Name) ($kind, $($entry.Functions.Count) functions)" | Add-Content $list
        foreach ($function in $entry.Functions) { "    $function" | Add-Content $list }
    }

    $load = @($libraries.Values | Where-Object { -not $_.Delay } | ForEach-Object Name)
    $delay = @($libraries.Values | Where-Object { $_.Delay } | ForEach-Object Name)
    $flagged = @($libraries.Values | Where-Object { $name = $_.Name; $flaggedPatterns | Where-Object { $name -match $_ } } |
        ForEach-Object { if ($_.Delay) { "$($_.Name) (delay-loaded)" } else { $_.Name } })
    $compilers = @($libraries.Values | Where-Object { $_.Name -match '^d3dcompiler_' } | ForEach-Object Name)
    $summary.Add("$relative")
    $summary.Add("  loaded with the process ($($load.Count)): $($load -join ', ')")
    $summary.Add("  delay-loaded ($($delay.Count)): $(if ($delay.Count) { $delay -join ', ' } else { 'none' })")
    $summary.Add("  flagged (desktop only): $(if ($flagged.Count) { $flagged -join ', ' } else { 'none' })")
    $summary.Add("  d3dcompiler: $(if ($compilers.Count) { $compilers -join ', ' } else { 'not imported (ANGLE loads it at run time)' })")
}

$summary | Set-Content $summaryFile
$summary | ForEach-Object { Write-Output $_ }
if ($env:GITHUB_STEP_SUMMARY) {
    @('### Imports of the Xbox package', '', '```') + $summary + @('```') | Add-Content $env:GITHUB_STEP_SUMMARY
}
# The flags are in the summary above and in the step summary: informative, not an annotation of the
# run, as the console decides.
exit 0
