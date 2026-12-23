<#
.SYNOPSIS
  Runs cargo for FerroUI work on a Windows build host: one build at a time, a fixed number of
  compiler jobs, sccache when it is installed, less debug information, and a stop for any build
  that starts to download or build Skia.

.DESCRIPTION
  For a Windows machine that several people or agents use for builds, often over SSH
  (docs/porting/win32-platform.md, section 10.6). The script installs nothing and changes no
  setting of the machine; everything it sets is in the environment of the cargo it starts.

  - One build at a time, first come first served. Each caller takes a ticket in the queue
    directory and runs when its ticket is the oldest of a live process and the lock file is free.
    The lock is a file opened without sharing, so it is released when the process ends, however
    it ends; tickets of processes that no longer run are removed.
  - The toolchain is called directly. In an SSH session Windows refuses to follow some links that
    a user created (os error 448, "untrusted mount point"): the rustup proxy `cargo.exe` in
    `%USERPROFILE%\.cargo\bin` then fails to start ("No application is associated with the
    specified file for this operation"), and so does a tool reached through the links of winget
    (`%LOCALAPPDATA%\Microsoft\WinGet\Links`). The script runs `cargo.exe` of the toolchain
    itself, puts that toolchain's `bin` first on the path with RUSTC and RUSTDOC pointing into it,
    and resolves symbolic links (sccache, a cargo on the path) to the files they name.
  - The environment of the caller is left as it was: the variables the script sets for cargo are
    restored when it ends, also when it is called with `&`.
  - Compiler jobs: the number of logical processors, or BOUNDED_CARGO_JOBS. A `-j`/`--jobs`
    given to the script is replaced. Only the subcommands that build get `-j`.
  - sccache as the compiler wrapper when it is on the path and RUSTC_WRAPPER is not set
    (BOUNDED_CARGO_SCCACHE=0 turns it off; SCCACHE_CACHE_SIZE defaults to 30G).
  - Incremental compilation is off (CARGO_INCREMENTAL=0) unless BOUNDED_CARGO_INCREMENTAL is set:
    sccache cannot cache incremental crates, and the incremental folders grow without bound.
  - Debug builds keep line tables for the workspace crates and no debug information for
    dependencies (BOUNDED_CARGO_FULL_DEBUG=1 keeps cargo's defaults).
  - Free space: the build does not start with less than BOUNDED_CARGO_MIN_FREE_GB (default 15)
    free on the disk of the build output (exit code 75).
  - Skia guard: when the build script of `skia-bindings` starts, or Skia's `git-sync-deps` runs,
    the build is stopped (exit code 77). Running that build script means a download of Skia
    binaries or a build of Skia from source, gigabytes either way. A build that reuses an
    existing Skia build does not run the script and is not affected. BOUNDED_CARGO_ALLOW_SKIA_BUILD=1
    lets it run.

  Called with `&` from PowerShell: an unquoted `a,b` arrives as an array, and the script joins it
  with commas again, so `--features a,b` works; but PowerShell removes a bare `--`, so write it
  quoted (`'--'`) to pass arguments to the test binaries. With `-File` both arrive as written.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\windows\bounded-cargo.ps1 test -p ferroui-base --lib

.EXAMPLE
  $env:CARGO_TARGET_DIR = 'D:\ferroui-target'; & .\scripts\windows\bounded-cargo.ps1 check -p ferroui-controls --features a,b

.NOTES
  Environment variables read:
    BOUNDED_CARGO_TOOLCHAIN        rustup toolchain name (default: RUSTUP_TOOLCHAIN, then
                                   rustup's default toolchain, then stable)
    BOUNDED_CARGO_JOBS             compiler jobs (default: logical processors)
    BOUNDED_CARGO_SCCACHE          0 to run without sccache
    BOUNDED_CARGO_INCREMENTAL      set to keep cargo's incremental default
    BOUNDED_CARGO_FULL_DEBUG       1 to keep cargo's debug information defaults
    BOUNDED_CARGO_MIN_FREE_GB      free space needed to start (default 15)
    BOUNDED_CARGO_ALLOW_SKIA_BUILD 1 to let a build download or build Skia
    BOUNDED_CARGO_STATE            directory of the queue and the lock
                                   (default: %LOCALAPPDATA%\FerroUI\bounded-cargo)
    BOUNDED_CARGO_ECHO             1 to print the command and settings and exit
  Exit codes: those of cargo; 2 usage or no cargo found; 75 not enough free space;
  77 stopped by the Skia guard.
#>

$ErrorActionPreference = 'Stop'
$prefix = 'bounded-cargo:'

function Write-Note([string]$text) { [Console]::Error.WriteLine("$prefix $text") }

# The file a symbolic link names, following links up to eight deep; the path itself when it is
# not a link. A process started over SSH may not follow the link itself (os error 448).
function Resolve-LinkTarget([string]$path) {
    $item = Get-Item -LiteralPath $path -ErrorAction SilentlyContinue
    $hops = 0
    while ($item -and $item.LinkType -eq 'SymbolicLink' -and $hops -lt 8) {
        $target = @($item.Target)[0]
        if (-not [System.IO.Path]::IsPathRooted($target)) {
            $target = Join-Path (Split-Path $item.FullName) $target
        }
        $item = Get-Item -LiteralPath $target -ErrorAction SilentlyContinue
        $hops++
    }
    if ($item) { return $item.FullName }
    $path
}

# Quotes one argument for a Windows command line (the rules of the MSVC runtime, which
# cargo and rustc parse with).
function ConvertTo-CommandLineArgument([string]$value) {
    if ($value.Length -gt 0 -and $value -notmatch '[\s"]') { return $value }
    $backslash = [char]92
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.Append('"')
    $pending = 0
    foreach ($ch in $value.ToCharArray()) {
        if ($ch -eq $backslash) { $pending++; continue }
        if ($ch -eq '"') {
            [void]$builder.Append($backslash, 2 * $pending + 1)
            [void]$builder.Append('"')
            $pending = 0
            continue
        }
        if ($pending -gt 0) { [void]$builder.Append($backslash, $pending); $pending = 0 }
        [void]$builder.Append($ch)
    }
    if ($pending -gt 0) { [void]$builder.Append($backslash, 2 * $pending) }
    [void]$builder.Append('"')
    $builder.ToString()
}

# The directory of the toolchain to run, or $null.
function Resolve-Toolchain {
    $rustupHome = $env:RUSTUP_HOME
    if (-not $rustupHome) { $rustupHome = Join-Path $env:USERPROFILE '.rustup' }
    $name = $env:BOUNDED_CARGO_TOOLCHAIN
    if (-not $name) { $name = $env:RUSTUP_TOOLCHAIN }
    if (-not $name) {
        $settings = Join-Path $rustupHome 'settings.toml'
        if (Test-Path $settings) {
            $match = Select-String -Path $settings -Pattern '^\s*default_toolchain\s*=\s*"([^"]+)"' |
                Select-Object -First 1
            if ($match) { $name = $match.Matches[0].Groups[1].Value }
        }
    }
    if (-not $name) { $name = 'stable' }
    $architecture = $env:PROCESSOR_ARCHITEW6432
    if (-not $architecture) { $architecture = $env:PROCESSOR_ARCHITECTURE }
    $triple = 'x86_64-pc-windows-msvc'
    if ($architecture -eq 'ARM64') { $triple = 'aarch64-pc-windows-msvc' }
    $toolchains = Join-Path $rustupHome 'toolchains'
    foreach ($candidate in @($name, "$name-$triple")) {
        $directory = Join-Path $toolchains $candidate
        if (Test-Path (Join-Path $directory 'bin\cargo.exe')) { return $directory }
    }
    $null
}

# Every process below $root, from one snapshot of the processes of the machine.
function Get-DescendantProcesses([int]$root, $snapshot) {
    $children = @{}
    foreach ($process in $snapshot) {
        $parent = [int]$process.ParentProcessId
        if (-not $children.ContainsKey($parent)) { $children[$parent] = New-Object System.Collections.ArrayList }
        [void]$children[$parent].Add($process)
    }
    $found = New-Object System.Collections.ArrayList
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue($root)
    $seen = @{ $root = $true }
    while ($queue.Count -gt 0) {
        $current = $queue.Dequeue()
        if (-not $children.ContainsKey($current)) { continue }
        foreach ($child in $children[$current]) {
            $id = [int]$child.ProcessId
            if ($seen.ContainsKey($id)) { continue }
            $seen[$id] = $true
            [void]$found.Add($child)
            $queue.Enqueue($id)
        }
    }
    $found
}

function Test-SkiaBuildStarted([int]$root) {
    $snapshot = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, ExecutablePath, CommandLine
    foreach ($process in (Get-DescendantProcesses $root $snapshot)) {
        $path = [string]$process.ExecutablePath
        $command = [string]$process.CommandLine
        # build\skia-bindings-<hash>\build-script-build.exe (older cargo) or
        # build\skia-bindings\<hash>\out\build_script_build.exe (cargo 1.100).
        if ($path -match '\\build\\skia-bindings(-[^\\]+|\\[^\\]+)\\(out\\)?build[-_]script[-_]') { return $true }
        if ($command -match 'git-sync-deps') { return $true }
    }
    $false
}

function Stop-ProcessTree([int]$id) {
    & taskkill.exe /PID $id /T /F *> $null
}

function Invoke-BoundedCargo($argv) {
    if ($argv.Count -eq 0) {
        Write-Note 'usage: bounded-cargo.ps1 <cargo subcommand> [args...]'
        return 2
    }

    # The arguments, with PowerShell's comma arrays joined again.
    $arguments = New-Object System.Collections.ArrayList
    foreach ($argument in $argv) {
        if ($argument -is [System.Array]) { [void]$arguments.Add(($argument -join ',')) }
        else { [void]$arguments.Add([string]$argument) }
    }
    $subcommand = $arguments[0]
    $rest = New-Object System.Collections.ArrayList
    $index = 1
    while ($index -lt $arguments.Count) {
        $argument = $arguments[$index]
        if ($argument -eq '--') {
            for ($i = $index; $i -lt $arguments.Count; $i++) { [void]$rest.Add($arguments[$i]) }
            break
        }
        if ($argument -eq '-j' -or $argument -eq '--jobs') { $index += 2; continue }
        if ($argument -match '^(-j.+|--jobs=.*)$') { $index++; continue }
        [void]$rest.Add($argument)
        $index++
    }

    # The toolchain.
    $toolchain = Resolve-Toolchain
    if ($toolchain) {
        $bin = Join-Path $toolchain 'bin'
        $cargo = Join-Path $bin 'cargo.exe'
        $env:PATH = "$bin;$env:PATH"
        $env:RUSTC = Join-Path $bin 'rustc.exe'
        $env:RUSTDOC = Join-Path $bin 'rustdoc.exe'
        $env:RUSTUP_TOOLCHAIN = Split-Path $toolchain -Leaf
        $toolchainName = Split-Path $toolchain -Leaf
    } else {
        $command = Get-Command cargo -ErrorAction SilentlyContinue
        if (-not $command) {
            Write-Note 'no Rust toolchain found (rustup toolchains or cargo on the path)'
            return 2
        }
        $cargo = Resolve-LinkTarget $command.Source
        $toolchainName = 'cargo on the path'
    }

    # Jobs, incremental compilation, sccache, debug information.
    $jobs = [Environment]::ProcessorCount
    if ($env:BOUNDED_CARGO_JOBS -match '^[1-9][0-9]*$') { $jobs = [int]$env:BOUNDED_CARGO_JOBS }
    $building = @('build', 'b', 'check', 'c', 'test', 't', 'run', 'r', 'bench', 'clippy', 'doc', 'd',
        'rustc', 'rustdoc', 'install', 'fix') -contains $subcommand
    if (-not $env:BOUNDED_CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }
    $sccache = $false
    if ($env:BOUNDED_CARGO_SCCACHE -ne '0' -and -not $env:RUSTC_WRAPPER) {
        $sccacheCommand = Get-Command sccache -ErrorAction SilentlyContinue
        if ($sccacheCommand) {
            $env:RUSTC_WRAPPER = Resolve-LinkTarget $sccacheCommand.Source
            if (-not $env:SCCACHE_CACHE_SIZE) { $env:SCCACHE_CACHE_SIZE = '30G' }
            $sccache = $true
        }
    }
    $command = New-Object System.Collections.ArrayList
    if ($env:BOUNDED_CARGO_FULL_DEBUG -ne '1') {
        [void]$command.AddRange(@('--config', 'profile.dev.debug="line-tables-only"',
            '--config', 'profile.dev.package."*".debug=false'))
    }
    [void]$command.Add($subcommand)
    if ($building) { [void]$command.AddRange(@('-j', [string]$jobs)) }
    [void]$command.AddRange($rest)
    $commandLine = ($command | ForEach-Object { ConvertTo-CommandLineArgument $_ }) -join ' '

    $summary = "toolchain $toolchainName"
    if ($building) { $summary += ", $jobs jobs" }
    if ($sccache) { $summary += ', sccache' }

    if ($env:BOUNDED_CARGO_ECHO -eq '1') {
        Write-Note $summary
        [Console]::Out.WriteLine("$cargo $commandLine")
        return 0
    }

    # Free space on the disk of the build output.
    $targetDirectory = $env:CARGO_TARGET_DIR
    if (-not $targetDirectory) { $targetDirectory = (Get-Location).ProviderPath }
    $minimumFree = 15
    if ($env:BOUNDED_CARGO_MIN_FREE_GB -match '^[0-9]+$') { $minimumFree = [int]$env:BOUNDED_CARGO_MIN_FREE_GB }
    $root = [System.IO.Path]::GetPathRoot([System.IO.Path]::GetFullPath($targetDirectory))
    if ($root) {
        $freeGb = [math]::Floor((New-Object System.IO.DriveInfo $root).AvailableFreeSpace / 1GB)
        if ($freeGb -lt $minimumFree) {
            Write-Note "only $freeGb GB free on $root (at least $minimumFree needed): not started"
            return 75
        }
    }

    # The queue and the lock.
    $state = $env:BOUNDED_CARGO_STATE
    if (-not $state) { $state = Join-Path $env:LOCALAPPDATA 'FerroUI\bounded-cargo' }
    $queueDirectory = Join-Path $state 'queue'
    New-Item -ItemType Directory -Force $queueDirectory | Out-Null
    $lockPath = Join-Path $state 'lock'
    $holderPath = Join-Path $state 'holder.txt'
    $what = "$((Get-Location).ProviderPath): cargo $($arguments -join ' ')"
    $ticketName = '{0:D20}-{1}' -f [DateTime]::UtcNow.Ticks, $PID
    $ticket = Join-Path $queueDirectory $ticketName
    Set-Content -Path $ticket -Value $what -Encoding UTF8

    $lock = $null
    $process = $null
    $exitCode = 1
    try {
        $announced = $false
        while ($true) {
            foreach ($entry in Get-ChildItem $queueDirectory -File) {
                $owner = ($entry.Name -split '-')[-1]
                if ($owner -match '^[0-9]+$' -and -not (Get-Process -Id ([int]$owner) -ErrorAction SilentlyContinue)) {
                    Remove-Item $entry.FullName -Force -ErrorAction SilentlyContinue
                }
            }
            $oldest = Get-ChildItem $queueDirectory -File | Sort-Object Name | Select-Object -First 1
            if ($oldest -and $oldest.Name -eq $ticketName) {
                try {
                    $lock = [System.IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'None')
                    break
                } catch [System.IO.IOException] { }
            }
            if (-not $announced) {
                $position = @(Get-ChildItem $queueDirectory -File).Count
                $holder = Get-Content $holderPath -ErrorAction SilentlyContinue
                Write-Note "queued ($position in the queue); lock held by: $holder"
                $announced = $true
            }
            Start-Sleep -Seconds 5
        }
        Set-Content -Path $holderPath -Value $what -Encoding UTF8
        Remove-Item $ticket -Force -ErrorAction SilentlyContinue

        Write-Note $summary
        $start = New-Object System.Diagnostics.ProcessStartInfo
        $start.FileName = $cargo
        $start.Arguments = $commandLine
        $start.UseShellExecute = $false
        $start.WorkingDirectory = (Get-Location).ProviderPath
        $process = [System.Diagnostics.Process]::Start($start)

        $stoppedForSkia = $false
        if ($env:BOUNDED_CARGO_ALLOW_SKIA_BUILD -eq '1') {
            $process.WaitForExit()
        } else {
            while (-not $process.WaitForExit(2000)) {
                if (Test-SkiaBuildStarted $process.Id) {
                    Stop-ProcessTree $process.Id
                    $stoppedForSkia = $true
                    break
                }
            }
            $process.WaitForExit()
        }
        if ($stoppedForSkia) {
            Write-Note 'stopped: this build started building or downloading Skia (the build script of'
            Write-Note 'skia-bindings ran). Reuse a target directory with an existing Skia build, set'
            Write-Note 'BOUNDED_CARGO_ALLOW_SKIA_BUILD=1 when the download or build is wanted, or leave it to CI.'
            $exitCode = 77
        } else {
            $exitCode = $process.ExitCode
        }
    } finally {
        if ($process -and -not $process.HasExited) { Stop-ProcessTree $process.Id }
        Remove-Item $ticket -Force -ErrorAction SilentlyContinue
        if ($lock) {
            Remove-Item $holderPath -Force -ErrorAction SilentlyContinue
            $lock.Dispose()
        }
    }
    $exitCode
}

# The variables set for cargo are restored for the caller (a script called with `&` runs in the
# caller's process).
$touched = @('PATH', 'RUSTC', 'RUSTDOC', 'RUSTUP_TOOLCHAIN', 'CARGO_INCREMENTAL', 'RUSTC_WRAPPER',
    'SCCACHE_CACHE_SIZE')
$saved = @{}
foreach ($name in $touched) { $saved[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
try {
    $code = @(Invoke-BoundedCargo $args)[-1]
} finally {
    foreach ($name in $touched) {
        if ($null -eq $saved[$name]) { Remove-Item "Env:\$name" -ErrorAction SilentlyContinue }
        else { Set-Item "Env:\$name" $saved[$name] }
    }
}
exit ([int]$code)
