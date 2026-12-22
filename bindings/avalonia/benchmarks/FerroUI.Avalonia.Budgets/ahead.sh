#!/bin/sh
# ahead.sh <folder of a program> <folder>: the program with all its assemblies compiled ahead with $CROSSGEN, as PublishReadyToRun has them
set -e
from=$1; to=$2; framework=$(dirname "$(dotnet --list-runtimes | sed -n 's/^Microsoft.NETCore.App \(11[^ ]*\) \[\(.*\)\]$/\2\/\1\/x/p' | tail -1)")
os=$(uname -s | sed 's/Darwin/osx/;s/Linux/linux/'); arch=$(uname -m | sed 's/aarch64/arm64/;s/x86_64/x64/')
cp -R "$from" "$to"
for one in $(cd "$from" && ls *.dll); do
    "$CROSSGEN" "$from/$one" -o "$to/$one" -r "$framework/*.dll" -r "$from/*.dll" --targetos "$os" --targetarch "$arch" -O > "$to/$one.log" && continue
    # One that has machine code already stays as it is.
    grep -q "already compiled\|is not a managed" "$to/$one.log" || { tail -3 "$to/$one.log"; exit 1; }
    cp "$from/$one" "$to/$one"
done
