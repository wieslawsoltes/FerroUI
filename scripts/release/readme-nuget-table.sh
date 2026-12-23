#!/bin/sh
# readme-nuget-table.sh [--check]: regenerates the table of the .NET 11 NuGet packages
# (FerroUI.Avalonia.* and FerroUI.SkiaSharp.*) in README.md between its two marker comments,
# derived from bindings/native-platforms.json. With --check nothing is written and a stale table
# is an error. Mirrors scripts/release/readme-crates-table.sh. See docs/release.md.
set -eu
exec python3 "$(dirname "$0")/nuget_packages.py" readme "$@"
